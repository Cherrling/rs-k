// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/alarmtimer-state-rust.h>
#include <linux/alarmtimer.h>
#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/posix-timers.h>
#include <linux/sched.h>
#include <linux/time.h>
#include <linux/types.h>

#define ALARMTIMER_TEST_WORKERS 4
#define ALARMTIMER_TEST_WORKER_ROUNDS 16
#define ALARMTIMER_TEST_REPEATS 64
#define ALARMTIMER_TEST_TIMEOUT_MS 1000
#define ALARMTIMER_TEST_FUTURE_NS (60 * NSEC_PER_SEC)
#define ALARMTIMER_TEST_EXPIRY_NS NSEC_PER_MSEC

struct alarmtimer_test_context {
	struct alarm alarm;
	struct completion fired;
};

struct alarmtimer_test_worker {
	struct completion started;
	struct completion done;
	struct completion *go;
	int ret;
};

struct alarmtimer_test_workers {
	struct completion go;
	struct alarmtimer_test_worker worker[ALARMTIMER_TEST_WORKERS];
	struct task_struct *task[ALARMTIMER_TEST_WORKERS];
};

static void alarmtimer_test_callback(struct alarm *alarm, ktime_t now)
{
	struct alarmtimer_test_context *ctx;

	(void)now;
	ctx = container_of(alarm, struct alarmtimer_test_context, alarm);
	complete(&ctx->fired);
}

static struct alarmtimer_test_context *
alarmtimer_test_context_create(struct kunit *test, enum alarmtimer_type type)
{
	struct alarmtimer_test_context *ctx;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	init_completion(&ctx->fired);
	alarm_init(&ctx->alarm, type, alarmtimer_test_callback);

	return ctx;
}

static void alarmtimer_test_start_cancel(struct kunit *test)
{
	struct alarmtimer_test_context *ctx;
	ktime_t expires;

	ctx = alarmtimer_test_context_create(test, ALARM_REALTIME);
	expires = ktime_get_real() + ALARMTIMER_TEST_FUTURE_NS;
	KUNIT_ASSERT_TRUE(test, alarm_start_timer(&ctx->alarm, expires, false));
	KUNIT_EXPECT_EQ(test, 1, alarm_cancel(&ctx->alarm));
	KUNIT_EXPECT_EQ(test, 0, alarm_cancel(&ctx->alarm));
	KUNIT_EXPECT_FALSE(test, completion_done(&ctx->fired));
}

static void alarmtimer_test_repeated_replace(struct kunit *test)
{
	struct alarmtimer_test_context *ctx;
	ktime_t expires;
	int i;

	ctx = alarmtimer_test_context_create(test, ALARM_REALTIME);
	for (i = 0; i < ALARMTIMER_TEST_REPEATS; i++) {
		expires = ktime_get_real() + ALARMTIMER_TEST_FUTURE_NS;
		KUNIT_ASSERT_TRUE(test, alarm_start_timer(&ctx->alarm, expires,
							  false));
		KUNIT_ASSERT_EQ(test, 1, alarm_cancel(&ctx->alarm));
		if (!(i & 15))
			cond_resched();
	}
}

static void alarmtimer_test_expiry(struct kunit *test)
{
	struct alarmtimer_test_context *ctx;
	bool fired;

	ctx = alarmtimer_test_context_create(test, ALARM_BOOTTIME);
	KUNIT_ASSERT_TRUE(test,
			  alarm_start_timer(&ctx->alarm,
					    ALARMTIMER_TEST_EXPIRY_NS, true));
	/* clang-format off */
	fired = wait_for_completion_timeout(&ctx->fired,
					    msecs_to_jiffies(ALARMTIMER_TEST_TIMEOUT_MS));
	/* clang-format on */
	KUNIT_EXPECT_TRUE(test, fired);
	KUNIT_EXPECT_EQ(test, 0, alarm_cancel(&ctx->alarm));
}

static void alarmtimer_test_remaining(struct kunit *test)
{
	struct alarmtimer_test_context *ctx;
	ktime_t now;
	ktime_t remaining;

	ctx = alarmtimer_test_context_create(test, ALARM_REALTIME);
	now = ktime_get_real();
	ctx->alarm.node.expires = now + ALARMTIMER_TEST_FUTURE_NS;
	remaining = alarm_expires_remaining(&ctx->alarm);
	KUNIT_EXPECT_GT(test, remaining, 0);
	KUNIT_EXPECT_LE(test, remaining, ALARMTIMER_TEST_FUTURE_NS);
	KUNIT_EXPECT_EQ(test, 0, alarm_cancel(&ctx->alarm));
}

static void alarmtimer_test_forward(struct kunit *test)
{
	struct alarmtimer_test_context *ctx;
	ktime_t interval = NSEC_PER_SEC;

	ctx = alarmtimer_test_context_create(test, ALARM_REALTIME);
	ctx->alarm.node.expires = 1 * NSEC_PER_SEC;
	KUNIT_EXPECT_EQ(test, 0,
			alarm_forward(&ctx->alarm, 500 * NSEC_PER_MSEC,
				      interval));
	KUNIT_EXPECT_EQ(test, 1 * NSEC_PER_SEC, ctx->alarm.node.expires);

	ctx->alarm.node.expires = 1 * NSEC_PER_SEC;
	KUNIT_EXPECT_EQ(test, 1,
			alarm_forward(&ctx->alarm, 1500 * NSEC_PER_MSEC,
				      interval));
	KUNIT_EXPECT_EQ(test, 2 * NSEC_PER_SEC, ctx->alarm.node.expires);

	ctx->alarm.node.expires = 1 * NSEC_PER_SEC;
	KUNIT_EXPECT_EQ(test, 2,
			alarm_forward(&ctx->alarm, 2500 * NSEC_PER_MSEC,
				      interval));
	KUNIT_EXPECT_EQ(test, 3 * NSEC_PER_SEC, ctx->alarm.node.expires);
}

static void alarmtimer_test_forward_now(struct kunit *test)
{
	struct alarmtimer_test_context *ctx;
	u64 overrun;

	ctx = alarmtimer_test_context_create(test, ALARM_REALTIME);
	ctx->alarm.node.expires = ktime_get_real() - 3 * NSEC_PER_SEC;
	overrun = alarm_forward_now(&ctx->alarm, NSEC_PER_SEC);
	KUNIT_EXPECT_GE(test, overrun, 3);
	KUNIT_EXPECT_GT(test, ctx->alarm.node.expires, ktime_get_real());
}

static int alarmtimer_test_worker(void *data)
{
	struct alarmtimer_test_worker *worker = data;
	struct alarm *alarm;
	int round;

	complete(&worker->started);
	wait_for_completion(worker->go);

	alarm = kzalloc_obj(*alarm);
	if (!alarm) {
		worker->ret = -ENOMEM;
		goto out;
	}

	for (round = 0; round < ALARMTIMER_TEST_WORKER_ROUNDS; round++) {
		alarm_init(alarm, round & 1 ? ALARM_REALTIME : ALARM_BOOTTIME,
			   alarmtimer_test_callback);
		if (!alarm_start_timer(alarm, ALARMTIMER_TEST_FUTURE_NS,
				       true) ||
		    alarm_cancel(alarm) != 1) {
			worker->ret = -EIO;
			break;
		}
	}

	kfree(alarm);
out:
	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();

	return worker->ret;
}

static void alarmtimer_test_stop_workers(void *data)
{
	struct alarmtimer_test_workers *workers = data;
	int i;

	complete_all(&workers->go);
	for (i = 0; i < ALARMTIMER_TEST_WORKERS; i++) {
		if (workers->task[i]) {
			kthread_stop(workers->task[i]);
			workers->task[i] = NULL;
		}
	}
}

static void alarmtimer_test_concurrent_workers(struct kunit *test)
{
	struct alarmtimer_test_workers *workers;
	int action_ret;
	int i;

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	init_completion(&workers->go);
	for (i = 0; i < ALARMTIMER_TEST_WORKERS; i++) {
		init_completion(&workers->worker[i].started);
		init_completion(&workers->worker[i].done);
	}
	/* clang-format off */
	action_ret = kunit_add_action_or_reset(test, alarmtimer_test_stop_workers,
					       workers);
	/* clang-format on */
	KUNIT_ASSERT_EQ(test, action_ret, 0);

	for (i = 0; i < ALARMTIMER_TEST_WORKERS; i++) {
		workers->worker[i].go = &workers->go;
		workers->task[i] = kthread_create(alarmtimer_test_worker,
						  &workers->worker[i],
						  "alarmtimer-test-%d", i);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, workers->task[i]);
		wake_up_process(workers->task[i]);
	}

	for (i = 0; i < ALARMTIMER_TEST_WORKERS; i++)
		wait_for_completion(&workers->worker[i].started);
	complete_all(&workers->go);

	for (i = 0; i < ALARMTIMER_TEST_WORKERS; i++) {
		wait_for_completion(&workers->worker[i].done);
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(workers->task[i]));
		workers->task[i] = NULL;
	}
	kunit_remove_action(test, alarmtimer_test_stop_workers, workers);
}

#ifdef CONFIG_RUST_ALARMTIMER_STATE
static void alarmtimer_test_noop_callback(struct alarm *alarm, ktime_t now)
{
	(void)alarm;
	(void)now;
}

static void alarmtimer_test_native_decisions(struct kunit *test)
{
	struct rust_alarmtimer_arm_result result;

	rust_alarmtimer_state_test_reset();
	/* clang-format off */
	KUNIT_EXPECT_EQ(test, ALARM_REALTIME,
			rust_alarmtimer_state_test_clock_type(CLOCK_REALTIME_ALARM));
	KUNIT_EXPECT_EQ(test, ALARM_BOOTTIME,
			rust_alarmtimer_state_test_clock_type(CLOCK_BOOTTIME_ALARM));
	KUNIT_EXPECT_EQ(test, -1,
			rust_alarmtimer_state_test_clock_type(CLOCK_REALTIME));
	KUNIT_EXPECT_TRUE(test,
			  rust_alarmtimer_state_test_type_valid(ALARM_REALTIME));
	KUNIT_EXPECT_TRUE(test,
			  rust_alarmtimer_state_test_type_valid(ALARM_BOOTTIME));
	KUNIT_EXPECT_FALSE(test,
			   rust_alarmtimer_state_test_type_valid(ALARM_NUMTYPE));
	/* clang-format on */

	result = rust_alarmtimer_state_test_arm(NSEC_PER_SEC, false, false,
						5 * NSEC_PER_SEC);
	KUNIT_EXPECT_EQ(test, 6 * NSEC_PER_SEC, result.expires);
	KUNIT_EXPECT_TRUE(test, result.starts);
	result = rust_alarmtimer_state_test_arm(NSEC_PER_SEC, true, true,
						5 * NSEC_PER_SEC);
	KUNIT_EXPECT_EQ(test, NSEC_PER_SEC, result.expires);
	KUNIT_EXPECT_FALSE(test, result.starts);
	result = rust_alarmtimer_state_test_arm(KTIME_MAX, false, true, 1);
	KUNIT_EXPECT_EQ(test, ktime_set(KTIME_SEC_MAX, 0), result.expires);
	KUNIT_EXPECT_FALSE(test, result.starts);
}

static void alarmtimer_test_native_failures(struct kunit *test)
{
	struct alarmtimer_test_context *ctx;
	struct k_itimer *timer;

	rust_alarmtimer_state_test_reset();
	ctx = alarmtimer_test_context_create(test, ALARM_REALTIME);
	rust_alarmtimer_state_test_fail_next(RUST_ALARMTIMER_STAGE_START);
	KUNIT_EXPECT_FALSE(test,
			   alarm_start_timer(&ctx->alarm, NSEC_PER_SEC, true));

	timer = kunit_kzalloc(test, sizeof(*timer), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, timer);
	rust_alarmtimer_state_test_fail_next(RUST_ALARMTIMER_STAGE_CREATE);
	KUNIT_EXPECT_EQ(test, -ENOMEM, alarm_timer_create(timer));
	rust_alarmtimer_state_test_fail_next(RUST_ALARMTIMER_STAGE_ARM);
	KUNIT_EXPECT_FALSE(test,
			   alarm_timer_arm(timer, NSEC_PER_SEC, false, false));
	KUNIT_EXPECT_EQ(test, 3, rust_alarmtimer_state_test_failure_count());
}

static void alarmtimer_test_native_clock_create(struct kunit *test)
{
	struct timespec64 tp = {};
	struct k_itimer *timer;
	ktime_t root;

	KUNIT_ASSERT_NOT_NULL(test, alarmtimer_get_rtcdev());
	KUNIT_EXPECT_EQ(test, 0, alarm_clock_getres(CLOCK_REALTIME_ALARM, &tp));
	KUNIT_EXPECT_EQ(test, 0, tp.tv_sec);
	KUNIT_EXPECT_GT(test, tp.tv_nsec, 0);
	KUNIT_EXPECT_EQ(test, -EINVAL, alarm_clock_get_ktime(CLOCK_REALTIME));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			alarm_clock_timespec(CLOCK_REALTIME, &tp));
	root = alarm_clock_get_ktime(CLOCK_REALTIME_ALARM);
	KUNIT_EXPECT_GT(test, root, 0);
	KUNIT_EXPECT_EQ(test, 0,
			alarm_clock_timespec(CLOCK_BOOTTIME_ALARM, &tp));

	timer = kunit_kzalloc(test, sizeof(*timer), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, timer);
	timer->it_clock = CLOCK_REALTIME_ALARM;
	KUNIT_ASSERT_EQ(test, 0, alarm_timer_create(timer));
	KUNIT_EXPECT_EQ(test, 0, alarm_cancel(&timer->it.alarm.alarmtimer));
}

static void alarmtimer_test_native_arm(struct kunit *test)
{
	struct k_itimer *timer;
	ktime_t now;

	timer = kunit_kzalloc(test, sizeof(*timer), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, timer);

	alarm_init(&timer->it.alarm.alarmtimer, ALARM_REALTIME,
		   alarmtimer_test_noop_callback);
	now = ktime_get_real();
	KUNIT_ASSERT_TRUE(test,
			  alarm_timer_arm(timer, NSEC_PER_SEC, false, true));
	KUNIT_EXPECT_GE(test, timer->it.alarm.alarmtimer.node.expires,
			now + NSEC_PER_SEC);
	KUNIT_ASSERT_TRUE(test, alarm_timer_arm(timer,
						now + ALARMTIMER_TEST_FUTURE_NS,
						true, false));
	KUNIT_EXPECT_EQ(test, 1,
			alarm_try_to_cancel(&timer->it.alarm.alarmtimer));
}

static void alarmtimer_test_native_stages(struct kunit *test)
{
	u32 stage;

	rust_alarmtimer_state_test_reset();
	rust_alarmtimer_state_test_observe_all();
	for (stage = 0; stage < RUST_ALARMTIMER_STAGE_COUNT; stage++)
		KUNIT_EXPECT_GE(test, rust_alarmtimer_state_test_count(stage),
				1);
}
#endif

static struct kunit_case alarmtimer_test_cases[] = {
	KUNIT_CASE(alarmtimer_test_start_cancel),
	KUNIT_CASE(alarmtimer_test_repeated_replace),
	KUNIT_CASE(alarmtimer_test_expiry),
	KUNIT_CASE(alarmtimer_test_remaining),
	KUNIT_CASE(alarmtimer_test_forward),
	KUNIT_CASE(alarmtimer_test_forward_now),
	KUNIT_CASE(alarmtimer_test_concurrent_workers),
#ifdef CONFIG_RUST_ALARMTIMER_STATE
	KUNIT_CASE(alarmtimer_test_native_decisions),
	KUNIT_CASE(alarmtimer_test_native_failures),
	KUNIT_CASE(alarmtimer_test_native_clock_create),
	KUNIT_CASE(alarmtimer_test_native_arm),
	KUNIT_CASE(alarmtimer_test_native_stages),
#endif
	{}
};

static struct kunit_suite alarmtimer_test_suite = {
	.name = "alarmtimer_state",
	.test_cases = alarmtimer_test_cases,
};

kunit_test_suite(alarmtimer_test_suite);

MODULE_DESCRIPTION("KUnit tests for alarm timer state");
MODULE_LICENSE("GPL");
