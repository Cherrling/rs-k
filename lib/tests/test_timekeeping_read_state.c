// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/timekeeping-read-state-rust.h>

#define TIMEKEEPING_READ_TEST_WORKERS 4
#define TIMEKEEPING_READ_TEST_ROUNDS 256

struct timekeeping_read_test_worker {
	struct completion started;
	struct completion done;
	struct completion *go;
	int ret;
};

struct timekeeping_read_test_workers {
	struct completion go;
	struct timekeeping_read_test_worker
		worker[TIMEKEEPING_READ_TEST_WORKERS];
	struct task_struct *task[TIMEKEEPING_READ_TEST_WORKERS];
};

static void timekeeping_read_test_fast_paths(struct kunit *test)
{
	u64 mono, boot, tai;
	int round;

	for (round = 0; round < 100; round++) {
		mono = ktime_get_mono_fast_ns();
		boot = ktime_get_boot_fast_ns();
		tai = ktime_get_tai_fast_ns();
		KUNIT_EXPECT_GE(test, boot, mono);
		KUNIT_EXPECT_GE(test, tai, mono);
		KUNIT_EXPECT_NE(test, ktime_get_raw_fast_ns(), 0);
		KUNIT_EXPECT_NE(test, ktime_get_real_fast_ns(), 0);
	}
}

static void timekeeping_read_test_representations(struct kunit *test)
{
	struct timespec64 real, mono, raw, coarse_real, coarse_mono;

	ktime_get_real_ts64(&real);
	ktime_get_ts64(&mono);
	ktime_get_raw_ts64(&raw);
	ktime_get_coarse_real_ts64(&coarse_real);
	ktime_get_coarse_ts64(&coarse_mono);

	KUNIT_EXPECT_GE(test, real.tv_nsec, 0);
	KUNIT_EXPECT_LT(test, real.tv_nsec, NSEC_PER_SEC);
	KUNIT_EXPECT_GE(test, mono.tv_nsec, 0);
	KUNIT_EXPECT_LT(test, mono.tv_nsec, NSEC_PER_SEC);
	KUNIT_EXPECT_GE(test, raw.tv_nsec, 0);
	KUNIT_EXPECT_LT(test, raw.tv_nsec, NSEC_PER_SEC);
	KUNIT_EXPECT_GE(test, coarse_real.tv_nsec, 0);
	KUNIT_EXPECT_LT(test, coarse_real.tv_nsec, NSEC_PER_SEC);
	KUNIT_EXPECT_GE(test, coarse_mono.tv_nsec, 0);
	KUNIT_EXPECT_LT(test, coarse_mono.tv_nsec, NSEC_PER_SEC);
	KUNIT_EXPECT_LE(test, coarse_real.tv_sec, real.tv_sec);
	KUNIT_EXPECT_LE(test, coarse_mono.tv_sec, mono.tv_sec);
}

static void timekeeping_read_test_offsets(struct kunit *test)
{
	ktime_t mono = ktime_get();
	ktime_t real = ktime_get_with_offset(TK_OFFS_REAL);
	ktime_t boot = ktime_get_coarse_with_offset(TK_OFFS_BOOT);
	ktime_t tai = ktime_mono_to_any(mono, TK_OFFS_TAI);
	ktime_t update;
	ktime_t offs_real = 0;
	ktime_t offs_boot = 0;
	ktime_t offs_tai = 0;
	u32 seq = 0;

	KUNIT_EXPECT_NE(test, real, 0);
	KUNIT_EXPECT_GE(test, boot, 0);
	KUNIT_EXPECT_GE(test, tai, mono);
	update = ktime_get_update_offsets_now(&seq, &offs_real, &offs_boot,
					      &offs_tai);
	KUNIT_EXPECT_NE(test, update, 0);
}

static void timekeeping_read_test_multigrain(struct kunit *test)
{
	struct timespec64 coarse, fine;
#ifdef CONFIG_RUST_TIMEKEEPING_READ_STATE
	ktime_t picked;
#endif

	ktime_get_coarse_real_ts64_mg(&coarse);
	ktime_get_real_ts64_mg(&fine);
	KUNIT_EXPECT_GE(test, fine.tv_sec, coarse.tv_sec);

#ifdef CONFIG_RUST_TIMEKEEPING_READ_STATE
	KUNIT_EXPECT_EQ(test, 120, timekeeping_read_test_offset_time(100, 20));
	KUNIT_EXPECT_EQ(test, -999999960LL,
			timekeeping_read_test_leap_offset(200, 100, 40));
	KUNIT_EXPECT_EQ(test, 40,
			timekeeping_read_test_leap_offset(99, 100, 40));

	coarse.tv_sec = 10;
	coarse.tv_nsec = 500;
	picked = timekeeping_read_test_multigrain_pick(20000000000, 100000000,
						       coarse);
	KUNIT_EXPECT_EQ(test, 20100000000LL, picked);
	coarse.tv_sec = 2;
	coarse.tv_nsec = 0;
	picked = timekeeping_read_test_multigrain_pick(1000000000, 100000000,
						       coarse);
	KUNIT_EXPECT_EQ(test, 2000000000LL, picked);
#endif
}

static int timekeeping_read_test_worker(void *data)
{
	struct timekeeping_read_test_worker *worker = data;
	struct timespec64 ts;
	ktime_t offs_real;
	ktime_t offs_boot;
	ktime_t offs_tai;
	u32 seq;
	int round;

	complete(&worker->started);
	wait_for_completion(worker->go);

	for (round = 0; round < TIMEKEEPING_READ_TEST_ROUNDS; round++) {
		seq = 0;
		ktime_get_real_ts64(&ts);
		if (ts.tv_nsec < 0 || ts.tv_nsec >= NSEC_PER_SEC) {
			worker->ret = -EINVAL;
			break;
		}
		ktime_get_ts64(&ts);
		if (ts.tv_nsec < 0 || ts.tv_nsec >= NSEC_PER_SEC) {
			worker->ret = -EINVAL;
			break;
		}
		ktime_get_raw_ts64(&ts);
		if (ts.tv_nsec < 0 || ts.tv_nsec >= NSEC_PER_SEC) {
			worker->ret = -EINVAL;
			break;
		}

		(void)ktime_get_mono_fast_ns();
		(void)ktime_get_raw_fast_ns();
		(void)ktime_get_boot_fast_ns();
		(void)ktime_get_tai_fast_ns();
		(void)ktime_get_real_fast_ns();
		(void)ktime_get();
		(void)ktime_get_raw();
		(void)ktime_get_resolution_ns();
		(void)ktime_get_seconds();
		(void)ktime_get_real_seconds();
		(void)__ktime_get_real_seconds();
		ktime_get_coarse_real_ts64(&ts);
		ktime_get_coarse_ts64(&ts);
		ktime_get_coarse_real_ts64_mg(&ts);
		ktime_get_real_ts64_mg(&ts);
		getboottime64(&ts);
		(void)ktime_get_update_offsets_now(&seq, &offs_real, &offs_boot,
						   &offs_tai);
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return worker->ret;
}

static void timekeeping_read_test_stop_workers(void *data)
{
	struct timekeeping_read_test_workers *workers = data;
	int i;

	complete_all(&workers->go);
	for (i = 0; i < TIMEKEEPING_READ_TEST_WORKERS; i++) {
		if (workers->task[i]) {
			kthread_stop(workers->task[i]);
			workers->task[i] = NULL;
		}
	}
}

static void timekeeping_read_test_concurrent(struct kunit *test)
{
	struct timekeeping_read_test_workers *workers;
	void (*stop_workers)(void *) = timekeeping_read_test_stop_workers;
	int ret;
	int i;

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	init_completion(&workers->go);
	ret = kunit_add_action_or_reset(test, stop_workers, workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	for (i = 0; i < TIMEKEEPING_READ_TEST_WORKERS; i++) {
		init_completion(&workers->worker[i].started);
		init_completion(&workers->worker[i].done);
		workers->worker[i].go = &workers->go;
		workers->task[i] = kthread_create(timekeeping_read_test_worker,
						  &workers->worker[i],
						  "timekeeping-read-%d", i);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, workers->task[i]);
		wake_up_process(workers->task[i]);
	}

	for (i = 0; i < TIMEKEEPING_READ_TEST_WORKERS; i++)
		wait_for_completion(&workers->worker[i].started);
	complete_all(&workers->go);

	for (i = 0; i < TIMEKEEPING_READ_TEST_WORKERS; i++) {
		wait_for_completion(&workers->worker[i].done);
		ret = kthread_stop(workers->task[i]);
		workers->task[i] = NULL;
		KUNIT_EXPECT_EQ(test, 0, ret);
	}
	kunit_remove_action(test, stop_workers, workers);
}

#ifdef CONFIG_RUST_TIMEKEEPING_READ_STATE
static void timekeeping_read_test_native_failures(struct kunit *test)
{
	struct timespec64 ts = {};
	ktime_t offs = 0;
	unsigned int stage;
	u32 seq = 0;

	rust_timekeeping_read_test_reset();

	stage = RUST_TIMEKEEPING_READ_STAGE_FAST;
	rust_timekeeping_read_test_fail_next(stage);
	(void)ktime_get_mono_fast_ns();
	KUNIT_EXPECT_EQ(test, 1, rust_timekeeping_read_test_failure_count());

	stage = RUST_TIMEKEEPING_READ_STAGE_REALTIME;
	rust_timekeeping_read_test_fail_next(stage);
	ktime_get_real_ts64(&ts);
	KUNIT_EXPECT_EQ(test, 2, rust_timekeeping_read_test_failure_count());

	stage = RUST_TIMEKEEPING_READ_STAGE_MONOTONIC;
	rust_timekeeping_read_test_fail_next(stage);
	(void)ktime_get();
	KUNIT_EXPECT_EQ(test, 3, rust_timekeeping_read_test_failure_count());

	stage = RUST_TIMEKEEPING_READ_STAGE_OFFSET;
	rust_timekeeping_read_test_fail_next(stage);
	(void)ktime_get_with_offset(TK_OFFS_REAL);
	KUNIT_EXPECT_EQ(test, 4, rust_timekeeping_read_test_failure_count());

	stage = RUST_TIMEKEEPING_READ_STAGE_RAW;
	rust_timekeeping_read_test_fail_next(stage);
	ktime_get_raw_ts64(&ts);
	KUNIT_EXPECT_EQ(test, 5, rust_timekeeping_read_test_failure_count());

	stage = RUST_TIMEKEEPING_READ_STAGE_SECONDS;
	rust_timekeeping_read_test_fail_next(stage);
	(void)ktime_get_seconds();
	KUNIT_EXPECT_EQ(test, 6, rust_timekeeping_read_test_failure_count());

	stage = RUST_TIMEKEEPING_READ_STAGE_COARSE;
	rust_timekeeping_read_test_fail_next(stage);
	ktime_get_coarse_real_ts64(&ts);
	KUNIT_EXPECT_EQ(test, 7, rust_timekeeping_read_test_failure_count());

	stage = RUST_TIMEKEEPING_READ_STAGE_MULTIGRAIN;
	rust_timekeeping_read_test_fail_next(stage);
	ktime_get_real_ts64_mg(&ts);
	KUNIT_EXPECT_EQ(test, 8, rust_timekeeping_read_test_failure_count());

	stage = RUST_TIMEKEEPING_READ_STAGE_UPDATE;
	rust_timekeeping_read_test_fail_next(stage);
	(void)ktime_get_update_offsets_now(&seq, &offs, &offs, &offs);
	KUNIT_EXPECT_EQ(test, 9, rust_timekeeping_read_test_failure_count());
}

static void timekeeping_read_test_native_stages(struct kunit *test)
{
	unsigned int stage;

	rust_timekeeping_read_test_reset();
	rust_timekeeping_read_test_observe_all();
	for (stage = 0; stage < RUST_TIMEKEEPING_READ_STAGE_COUNT; stage++)
		KUNIT_EXPECT_GE(test, rust_timekeeping_read_test_count(stage),
				1);
}
#endif

static struct kunit_case timekeeping_read_test_cases[] = {
	KUNIT_CASE(timekeeping_read_test_fast_paths),
	KUNIT_CASE(timekeeping_read_test_representations),
	KUNIT_CASE(timekeeping_read_test_offsets),
	KUNIT_CASE(timekeeping_read_test_multigrain),
	KUNIT_CASE(timekeeping_read_test_concurrent),
#ifdef CONFIG_RUST_TIMEKEEPING_READ_STATE
	KUNIT_CASE(timekeeping_read_test_native_failures),
	KUNIT_CASE(timekeeping_read_test_native_stages),
#endif
	{}
};

static struct kunit_suite timekeeping_read_test_suite = {
	.name = "timekeeping_read_state",
	.test_cases = timekeeping_read_test_cases,
};

kunit_test_suite(timekeeping_read_test_suite);

MODULE_DESCRIPTION("KUnit tests for timekeeping read state");
MODULE_LICENSE("GPL");
