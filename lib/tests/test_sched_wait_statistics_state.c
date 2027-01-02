// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/sched-wait-statistics-state-rust.h>
#include <linux/sched.h>
#include <linux/slab.h>

#define SCHED_WAIT_STATS_WORKERS 4
#define SCHED_WAIT_STATS_ITERATIONS 64
#define SCHED_WAIT_TEST_TASK_ON_RQ_MIGRATING 2

struct sched_wait_stats_worker {
	struct completion started;
	struct completion finished;
	atomic_t loops;
	bool ok;
	struct sched_statistics stats;
};

static struct sched_statistics *
sched_wait_stats_clear(struct sched_statistics *stats)
{
	memset(stats, 0, sizeof(*stats));
	return stats;
}

static bool sched_wait_stats_runtime_eq(s64 value, u64 expected)
{
	return (u64)value == expected;
}

static bool sched_wait_stats_iteration(struct sched_wait_stats_worker *worker)
{
	struct sched_statistics *stats = &worker->stats;
	u64 clock_now;
	u64 wait_start;
	u64 wait_delta;
	u64 sleep_start;
	u64 sleep_delta;
	u64 block_start;
	u64 block_delta;
	u64 sleep_sum;
	u64 block_sum;

	stats->wait_start = 0;
	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_START, NULL, stats);
	if (stats->wait_start != clock_now)
		return false;

	wait_start = clock_now - clock_now / 2;
	stats->wait_start = wait_start;
	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_END, NULL, stats);
	wait_delta = clock_now - wait_start;
	if (stats->wait_start || !stats->wait_count ||
	    stats->wait_sum < wait_delta)
		return false;

	sleep_start = clock_now - clock_now / 4;
	block_start = clock_now - clock_now / 8;
	stats->sleep_start = sleep_start;
	stats->block_start = block_start;
	stats->sleep_max = 0;
	stats->block_max = 0;
	stats->sum_sleep_runtime = 0;
	stats->sum_block_runtime = 0;

	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_ENQUEUE_SLEEPER, NULL, stats);
	sleep_delta = clock_now - sleep_start;
	block_delta = clock_now - block_start;
	sleep_sum = sleep_delta + block_delta;
	block_sum = block_delta;

	if (stats->sleep_start || stats->block_start ||
	    stats->sleep_max != sleep_delta ||
	    stats->block_max != block_delta ||
	    !sched_wait_stats_runtime_eq(stats->sum_sleep_runtime, sleep_sum) ||
	    !sched_wait_stats_runtime_eq(stats->sum_block_runtime, block_sum))
		return false;

	return true;
}

static int sched_wait_stats_worker(void *data)
{
	struct sched_wait_stats_worker *worker = data;
	unsigned int loops;

	complete(&worker->started);
	for (loops = 0; loops < SCHED_WAIT_STATS_ITERATIONS; loops++) {
		if (!sched_wait_stats_iteration(worker)) {
			worker->ok = false;
			break;
		}
		atomic_inc(&worker->loops);
	}
	complete(&worker->finished);
	while (!kthread_should_stop())
		schedule_timeout_idle(1);

	return 0;
}

static void sched_wait_stats_test_wait_start(struct kunit *test)
{
	struct sched_statistics stats = {};
	u64 clock_now;
	u64 previous;
	u64 expected;

	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_START, NULL, &stats);
	KUNIT_EXPECT_EQ(test, clock_now, stats.wait_start);

	previous = clock_now / 2;
	stats.wait_start = previous;
	expected = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_START, current, &stats);
	KUNIT_EXPECT_EQ(test, expected - previous, stats.wait_start);

	stats.wait_start = U64_MAX;
	expected = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_START, current, &stats);
	KUNIT_EXPECT_EQ(test, expected, stats.wait_start);

	stats.wait_start = U64_MAX;
	expected = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_START, NULL, &stats);
	KUNIT_EXPECT_EQ(test, expected, stats.wait_start);
}

static void sched_wait_stats_test_wait_end(struct kunit *test)
{
	struct sched_statistics stats = {};
	struct task_struct *migrating;
	u64 clock_now;
	u64 wait_start;
	u64 delta;
	u64 wait_sum;
	u64 expected;

	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_START, NULL, &stats);
	wait_start = clock_now - clock_now / 2;
	stats.wait_start = wait_start;
	stats.wait_count = 2;
	stats.wait_sum = 7;
	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_END, NULL, &stats);
	delta = clock_now - wait_start;
	KUNIT_EXPECT_EQ(test, delta, stats.wait_max);
	KUNIT_EXPECT_EQ(test, 3ULL, stats.wait_count);
	KUNIT_EXPECT_EQ(test, 7ULL + delta, stats.wait_sum);
	KUNIT_EXPECT_EQ(test, 0ULL, stats.wait_start);
	wait_sum = stats.wait_sum;

	wait_start = clock_now;
	stats.wait_start = wait_start;
	stats.wait_max = U64_MAX;
	stats.wait_count = 3;
	stats.wait_sum = wait_sum;
	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_END, current, &stats);
	delta = clock_now - wait_start;
	KUNIT_EXPECT_EQ(test, U64_MAX, stats.wait_max);
	KUNIT_EXPECT_EQ(test, 4ULL, stats.wait_count);
	KUNIT_EXPECT_EQ(test, wait_sum + delta, stats.wait_sum);
	KUNIT_EXPECT_EQ(test, 0ULL, stats.wait_start);

	migrating = kunit_kzalloc(test, sizeof(*migrating), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, migrating);
	migrating->on_rq = SCHED_WAIT_TEST_TASK_ON_RQ_MIGRATING;
	stats = (struct sched_statistics){};
	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_START, NULL, &stats);
	wait_start = clock_now - clock_now / 2;
	stats.wait_start = wait_start;
	stats.wait_max = 41ULL;
	stats.wait_count = 5ULL;
	stats.wait_sum = 23ULL;
#ifdef CONFIG_RUST_SCHED_WAIT_STATISTICS_STATE
	rust_sched_wait_stats_test_reset(&stats);
#endif
	expected = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_END, migrating, &stats);
	delta = expected - wait_start;
	KUNIT_EXPECT_EQ(test, delta, stats.wait_start);
	KUNIT_EXPECT_EQ(test, 41ULL, stats.wait_max);
	KUNIT_EXPECT_EQ(test, 5ULL, stats.wait_count);
	KUNIT_EXPECT_EQ(test, 23ULL, stats.wait_sum);
#ifdef CONFIG_RUST_SCHED_WAIT_STATISTICS_STATE
	KUNIT_EXPECT_EQ(test, 0U,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_WAIT_TRACE));
#endif
}

static void sched_wait_stats_test_enqueue_sleeper(struct kunit *test)
{
	struct sched_statistics stats = {};
	bool old_iowait = current->in_iowait;
	u64 clock_now;
	u64 sleep_start;
	u64 block_start;
	u64 sleep_delta;
	u64 block_delta;
	u64 sleep_sum;
	u64 block_sum;

	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_START, NULL, &stats);
	stats = (struct sched_statistics){};
	sleep_start = clock_now - clock_now / 2;
	stats.sleep_start = sleep_start;
	stats.sleep_max = 10;
	stats.sum_sleep_runtime = 17;
	stats.block_start = 0;
	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_ENQUEUE_SLEEPER, NULL, &stats);
	sleep_delta = clock_now - sleep_start;
	KUNIT_EXPECT_EQ(test, sleep_delta, stats.sleep_max);
	KUNIT_EXPECT_EQ(test, 0ULL, stats.sleep_start);
	KUNIT_EXPECT_TRUE(test,
			  sched_wait_stats_runtime_eq(stats.sum_sleep_runtime,
						      17U + sleep_delta));
	KUNIT_EXPECT_EQ(test, 0ULL, stats.block_start);

	stats = (struct sched_statistics){};
	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_START, NULL, &stats);
	sleep_start = clock_now - clock_now / 2;
	block_start = clock_now - clock_now / 4;
	stats.sleep_start = sleep_start;
	stats.block_start = block_start;
	stats.sum_sleep_runtime = 5;
	stats.sum_block_runtime = 7;
	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_ENQUEUE_SLEEPER, NULL, &stats);
	sleep_delta = clock_now - sleep_start;
	block_delta = clock_now - block_start;
	sleep_sum = 5U + sleep_delta + block_delta;
	block_sum = 7U + block_delta;
	KUNIT_EXPECT_EQ(test, sleep_delta, stats.sleep_max);
	KUNIT_EXPECT_EQ(test, block_delta, stats.block_max);
	KUNIT_EXPECT_EQ(test, 0ULL, stats.sleep_start);
	KUNIT_EXPECT_EQ(test, 0ULL, stats.block_start);
	KUNIT_EXPECT_TRUE(test, sched_wait_stats_runtime_eq(
					stats.sum_sleep_runtime, sleep_sum));
	KUNIT_EXPECT_TRUE(test, sched_wait_stats_runtime_eq(
					stats.sum_block_runtime, block_sum));
	KUNIT_EXPECT_EQ(test, 0ULL, stats.iowait_count);
	KUNIT_EXPECT_EQ(test, 0ULL, stats.iowait_sum);

	stats = (struct sched_statistics){};
	stats.sleep_start = clock_now + (1ULL << 62);
	stats.sleep_max = U64_MAX;
	stats.sum_sleep_runtime = -19;
	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_ENQUEUE_SLEEPER, NULL, &stats);
	KUNIT_EXPECT_EQ(test, U64_MAX, stats.sleep_max);
	KUNIT_EXPECT_EQ(test, 0ULL, stats.sleep_start);
	KUNIT_EXPECT_EQ(test, -19LL, stats.sum_sleep_runtime);

	stats = (struct sched_statistics){};
	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_START, NULL, &stats);
	block_start = clock_now - clock_now / 2;
	stats.block_start = block_start;
	stats.iowait_count = 3;
	stats.iowait_sum = 11;
	stats.sum_sleep_runtime = 9;
	stats.sum_block_runtime = 13;
	current->in_iowait = 1;
	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_ENQUEUE_SLEEPER, current, &stats);
	current->in_iowait = old_iowait;
	block_delta = clock_now - block_start;
	KUNIT_EXPECT_EQ(test, 4ULL, stats.iowait_count);
	KUNIT_EXPECT_EQ(test, 11ULL + block_delta, stats.iowait_sum);
	KUNIT_EXPECT_TRUE(test,
			  sched_wait_stats_runtime_eq(stats.sum_sleep_runtime,
						      9U + block_delta));
	KUNIT_EXPECT_TRUE(test,
			  sched_wait_stats_runtime_eq(stats.sum_block_runtime,
						      13U + block_delta));
	KUNIT_EXPECT_EQ(test, 0ULL, stats.block_start);

	stats = (struct sched_statistics){};
	stats.sleep_max = 31;
	stats.block_max = 37;
	stats.sum_sleep_runtime = 41;
	stats.sum_block_runtime = 43;
	stats.iowait_sum = 47;
	stats.iowait_count = 53;
	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_ENQUEUE_SLEEPER, current, &stats);
	KUNIT_EXPECT_EQ(test, 31ULL, stats.sleep_max);
	KUNIT_EXPECT_EQ(test, 37ULL, stats.block_max);
	KUNIT_EXPECT_EQ(test, 41LL, stats.sum_sleep_runtime);
	KUNIT_EXPECT_EQ(test, 43LL, stats.sum_block_runtime);
	KUNIT_EXPECT_EQ(test, 47ULL, stats.iowait_sum);
	KUNIT_EXPECT_EQ(test, 53ULL, stats.iowait_count);
}

static void sched_wait_stats_test_four_workers(struct kunit *test)
{
	struct sched_wait_stats_worker workers[SCHED_WAIT_STATS_WORKERS];
	struct task_struct *tasks[SCHED_WAIT_STATS_WORKERS];
	unsigned int index;

	if (num_online_cpus() < SCHED_WAIT_STATS_WORKERS) {
		kunit_skip(test,
			   "wait-statistics concurrency requires four CPUs");
		return;
	}

	for (index = 0; index < SCHED_WAIT_STATS_WORKERS; index++) {
		init_completion(&workers[index].started);
		init_completion(&workers[index].finished);
		atomic_set(&workers[index].loops, 0);
		workers[index].ok = true;
		sched_wait_stats_clear(&workers[index].stats);
		tasks[index] = kthread_create(sched_wait_stats_worker,
					      &workers[index],
					      "sched-wait-stats-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
	}
	for (index = 0; index < SCHED_WAIT_STATS_WORKERS; index++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[index]));
	for (index = 0; index < SCHED_WAIT_STATS_WORKERS; index++)
		wait_for_completion(&workers[index].started);
	for (index = 0; index < SCHED_WAIT_STATS_WORKERS; index++)
		wait_for_completion(&workers[index].finished);
	for (index = 0; index < SCHED_WAIT_STATS_WORKERS; index++) {
		KUNIT_EXPECT_TRUE(test, workers[index].ok);
		KUNIT_ASSERT_EQ(test, 0, kthread_stop(tasks[index]));
		KUNIT_EXPECT_EQ(test, SCHED_WAIT_STATS_ITERATIONS,
				atomic_read(&workers[index].loops));
	}
}

#ifdef CONFIG_RUST_SCHED_WAIT_STATISTICS_STATE
static void sched_wait_stats_test_stage_order(struct kunit *test)
{
	struct sched_statistics stats = {};
	bool old_iowait = current->in_iowait;
	u64 clock_now;
	u64 wait_start;

	rust_sched_wait_stats_test_reset(&stats);
	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_START, current, &stats);
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_WAIT_SAMPLE));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_WAIT_BRANCH));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_WAIT_COMMIT));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_WAIT_COMPLETE));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_WAIT_STATS_STAGE_COMPLETE,
			rust_sched_wait_stats_test_last_stage());

	rust_sched_wait_stats_test_reset(&stats);
	wait_start = clock_now - clock_now / 2;
	stats.wait_start = wait_start;
	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_END, current, &stats);
	KUNIT_EXPECT_GT(test,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_WAIT_END_SAMPLE),
			0U);
	KUNIT_EXPECT_GT(test,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_WAIT_END_BRANCH),
			0U);
	KUNIT_EXPECT_GT(test,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_WAIT_TRACE),
			0U);
	KUNIT_EXPECT_GT(test,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_WAIT_AGGREGATE),
			0U);
	KUNIT_EXPECT_EQ(test, 0U,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_WAIT_MIGRATING));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_WAIT_STATS_STAGE_COMPLETE,
			rust_sched_wait_stats_test_last_stage());

	rust_sched_wait_stats_test_reset(&stats);
	stats = (struct sched_statistics){};
	stats.sleep_start = clock_now - clock_now / 2;
	stats.block_start = clock_now - clock_now / 4;
	current->in_iowait = 1;
	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_ENQUEUE_SLEEPER, current, &stats);
	current->in_iowait = old_iowait;
	KUNIT_EXPECT_GT(test,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_SLEEPER_SNAPSHOT),
			0U);
	KUNIT_EXPECT_GT(test,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_SLEEP_SAMPLE),
			0U);
	KUNIT_EXPECT_GT(test,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_SLEEP_COMMIT),
			0U);
	KUNIT_EXPECT_GT(test,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_SLEEP_TASK),
			0U);
	KUNIT_EXPECT_GT(test,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_BLOCK_SAMPLE),
			0U);
	KUNIT_EXPECT_GT(test,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_BLOCK_TASK),
			0U);
	KUNIT_EXPECT_GT(test,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_IOWAIT),
			0U);
	KUNIT_EXPECT_GT(test,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_BLOCK_TRACE),
			0U);
	KUNIT_EXPECT_GT(test,
			rust_sched_wait_stats_test_count(
				RUST_SCHED_WAIT_STATS_STAGE_BLOCK_LATENCY),
			0U);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_WAIT_STATS_STAGE_COMPLETE,
			rust_sched_wait_stats_test_last_stage());
}

static void
sched_wait_stats_assert_unchanged(struct kunit *test,
				  const struct sched_statistics *before,
				  const struct sched_statistics *after)
{
	KUNIT_EXPECT_EQ(test, before->wait_start, after->wait_start);
	KUNIT_EXPECT_EQ(test, before->wait_max, after->wait_max);
	KUNIT_EXPECT_EQ(test, before->wait_count, after->wait_count);
	KUNIT_EXPECT_EQ(test, before->wait_sum, after->wait_sum);
	KUNIT_EXPECT_EQ(test, before->sleep_start, after->sleep_start);
	KUNIT_EXPECT_EQ(test, before->sleep_max, after->sleep_max);
	KUNIT_EXPECT_EQ(test, before->sum_sleep_runtime,
			after->sum_sleep_runtime);
	KUNIT_EXPECT_EQ(test, before->block_start, after->block_start);
	KUNIT_EXPECT_EQ(test, before->block_max, after->block_max);
	KUNIT_EXPECT_EQ(test, before->sum_block_runtime,
			after->sum_block_runtime);
	KUNIT_EXPECT_EQ(test, before->iowait_sum, after->iowait_sum);
	KUNIT_EXPECT_EQ(test, before->iowait_count, after->iowait_count);
}

static void sched_wait_stats_fail_commit(struct kunit *test, unsigned int call,
					 struct task_struct *task,
					 struct sched_statistics *stats,
					 unsigned int failure)
{
	struct sched_statistics before = *stats;
	u64 clock_now;

	rust_sched_wait_stats_test_reset(stats);
	rust_sched_wait_stats_test_fail_next(failure);
	clock_now = sched_wait_statistics_state_test_call(call, task, stats);
	KUNIT_EXPECT_EQ(test, 1U, rust_sched_wait_stats_test_failure_count());
	KUNIT_EXPECT_EQ(test, failure,
			rust_sched_wait_stats_test_last_failure());
	KUNIT_EXPECT_EQ(test, RUST_SCHED_WAIT_STATS_STAGE_ROLLBACK,
			rust_sched_wait_stats_test_last_stage());
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_wait_stats_test_should_fail(failure));
	sched_wait_stats_assert_unchanged(test, &before, stats);

	clock_now = sched_wait_statistics_state_test_call(call, task, stats);
	KUNIT_EXPECT_EQ(test, 1U, rust_sched_wait_stats_test_failure_count());
	KUNIT_EXPECT_NE(test, clock_now, (u64)0);
}

static void sched_wait_stats_test_failure_rollback(struct kunit *test)
{
	struct sched_statistics stats = {};
	struct task_struct *migrating;
	u64 clock_now;

	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_START, NULL, &stats);
	stats.wait_start = clock_now / 2;
	stats.wait_max = 11;
	stats.wait_count = 13;
	stats.wait_sum = 17;
	sched_wait_stats_fail_commit(test,
				     RUST_SCHED_WAIT_STATS_CALL_WAIT_START,
				     current, &stats,
				     RUST_SCHED_WAIT_STATS_FAIL_ADMISSION);
	stats.wait_start = clock_now / 2;
	stats.wait_max = 11;
	stats.wait_count = 13;
	stats.wait_sum = 17;
	sched_wait_stats_fail_commit(test,
				     RUST_SCHED_WAIT_STATS_CALL_WAIT_START,
				     current, &stats,
				     RUST_SCHED_WAIT_STATS_FAIL_BRANCH);
	stats.wait_start = clock_now / 2;
	stats.wait_max = 11;
	stats.wait_count = 13;
	stats.wait_sum = 17;
	sched_wait_stats_fail_commit(test,
				     RUST_SCHED_WAIT_STATS_CALL_WAIT_START,
				     current, &stats,
				     RUST_SCHED_WAIT_STATS_FAIL_COMMIT);

	migrating = kunit_kzalloc(test, sizeof(*migrating), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, migrating);
	migrating->on_rq = SCHED_WAIT_TEST_TASK_ON_RQ_MIGRATING;
	stats = (struct sched_statistics){};
	clock_now = sched_wait_statistics_state_test_call(
		RUST_SCHED_WAIT_STATS_CALL_WAIT_START, NULL, &stats);
	stats.wait_start = clock_now / 2;
	stats.wait_max = 19;
	stats.wait_count = 23;
	stats.wait_sum = 29;
	sched_wait_stats_fail_commit(test, RUST_SCHED_WAIT_STATS_CALL_WAIT_END,
				     migrating, &stats,
				     RUST_SCHED_WAIT_STATS_FAIL_BRANCH);
	stats.wait_start = clock_now / 2;
	stats.wait_max = 19;
	stats.wait_count = 23;
	stats.wait_sum = 29;
	sched_wait_stats_fail_commit(test, RUST_SCHED_WAIT_STATS_CALL_WAIT_END,
				     migrating, &stats,
				     RUST_SCHED_WAIT_STATS_FAIL_COMMIT);

	stats.wait_start = clock_now / 2;
	stats.wait_max = 19;
	stats.wait_count = 23;
	stats.wait_sum = 29;
	sched_wait_stats_fail_commit(test, RUST_SCHED_WAIT_STATS_CALL_WAIT_END,
				     current, &stats,
				     RUST_SCHED_WAIT_STATS_FAIL_COMMIT);

	stats = (struct sched_statistics){};
	stats.sleep_start = clock_now / 2;
	stats.block_start = clock_now / 3;
	stats.sleep_max = 31;
	stats.block_max = 37;
	stats.sum_sleep_runtime = 41;
	stats.sum_block_runtime = 43;
	sched_wait_stats_fail_commit(test,
				     RUST_SCHED_WAIT_STATS_CALL_ENQUEUE_SLEEPER,
				     NULL, &stats,
				     RUST_SCHED_WAIT_STATS_FAIL_BRANCH);
	stats.sleep_start = clock_now / 2;
	stats.block_start = clock_now / 3;
	stats.sleep_max = 31;
	stats.block_max = 37;
	stats.sum_sleep_runtime = 41;
	stats.sum_block_runtime = 43;
	sched_wait_stats_fail_commit(test,
				     RUST_SCHED_WAIT_STATS_CALL_ENQUEUE_SLEEPER,
				     NULL, &stats,
				     RUST_SCHED_WAIT_STATS_FAIL_COMMIT);
	stats = (struct sched_statistics){};
	stats.block_start = clock_now / 3;
	stats.block_max = 37;
	stats.sum_sleep_runtime = 41;
	stats.sum_block_runtime = 43;
	sched_wait_stats_fail_commit(test,
				     RUST_SCHED_WAIT_STATS_CALL_ENQUEUE_SLEEPER,
				     NULL, &stats,
				     RUST_SCHED_WAIT_STATS_FAIL_COMMIT);
}
#endif

static struct kunit_case sched_wait_statistics_state_cases[] = {
	KUNIT_CASE(sched_wait_stats_test_wait_start),
	KUNIT_CASE(sched_wait_stats_test_wait_end),
	KUNIT_CASE(sched_wait_stats_test_enqueue_sleeper),
	KUNIT_CASE(sched_wait_stats_test_four_workers),
#ifdef CONFIG_RUST_SCHED_WAIT_STATISTICS_STATE
	KUNIT_CASE(sched_wait_stats_test_stage_order),
	KUNIT_CASE(sched_wait_stats_test_failure_rollback),
#endif
	{}
};

static struct kunit_suite sched_wait_statistics_state_suite = {
	.name = "sched-wait-statistics-state",
	.test_cases = sched_wait_statistics_state_cases,
};

kunit_test_suite(sched_wait_statistics_state_suite);
