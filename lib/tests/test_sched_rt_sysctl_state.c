// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/jiffies.h>
#include <linux/kernel.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched/autogroup.h>
#include <linux/sched-rt-sysctl-state-rust.h>
#include <linux/slab.h>
#include <linux/sprintf.h>
#include <linux/string.h>

#define SCHED_RT_SYSCTL_WORKERS 4
#define SCHED_RT_SYSCTL_ITERATIONS 8

struct sched_rt_sysctl_worker {
	struct completion started;
	struct completion finished;
	atomic_t loops;
	bool ok;
	unsigned int index;
};

static void sched_rt_sysctl_test_restore(void *data)
{
	const struct sched_rt_sysctl_test_state *state = data;

	sched_rt_sysctl_state_test_restore(state);
}

static struct sched_rt_sysctl_test_state *
sched_rt_sysctl_test_guard(struct kunit *test)
{
	struct sched_rt_sysctl_test_state *state;

	state = kunit_kzalloc(test, sizeof(*state), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, state);
	sched_rt_sysctl_state_test_snapshot(state);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, sched_rt_sysctl_test_restore,
					 state));
	return state;
}

static int sched_rt_sysctl_write_text(int call, const char *text)
{
	char buffer[64] = {};
	size_t len;
	loff_t pos = 0;

	len = strlen(text);
	if (len >= sizeof(buffer))
		return -E2BIG;
	memcpy(buffer, text, len);
	return sched_rt_sysctl_state_test_call(call, 1, buffer, &len, &pos);
}

static int sched_rt_sysctl_write_int(int call, int value)
{
	char buffer[32];
	int length;

	length = snprintf(buffer, sizeof(buffer), "%d\n", value);
	if (length < 0 || length >= sizeof(buffer))
		return -E2BIG;
	return sched_rt_sysctl_write_text(call, buffer);
}

static int sched_rt_sysctl_read(int call, char *buffer, size_t size)
{
	size_t len;
	loff_t pos = 0;

	if (!size)
		return -EINVAL;
	memset(buffer, 0, size);
	len = size - 1;
	return sched_rt_sysctl_state_test_call(call, 0, buffer, &len, &pos);
}

static void
sched_rt_sysctl_assert_state(struct kunit *test,
			     const struct sched_rt_sysctl_test_state *expected)
{
	struct sched_rt_sysctl_test_state actual;

	sched_rt_sysctl_state_test_snapshot(&actual);
	KUNIT_EXPECT_EQ(test, expected->rt_period, actual.rt_period);
	KUNIT_EXPECT_EQ(test, expected->rt_runtime, actual.rt_runtime);
	KUNIT_EXPECT_EQ(test, expected->rr_sysctl_ms, actual.rr_sysctl_ms);
	KUNIT_EXPECT_EQ(test, expected->rr_timeslice, actual.rr_timeslice);
}

static void sched_rt_sysctl_test_read_write(struct kunit *test)
{
	char buffer[32];
	char expected[32];
	struct sched_rt_sysctl_test_state state;
	int length;

	sched_rt_sysctl_test_guard(test);

	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_RUNTIME, -1));
	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD, 2000000));
	sched_rt_sysctl_state_test_snapshot(&state);
	KUNIT_EXPECT_EQ(test, 2000000, state.rt_period);
	KUNIT_EXPECT_EQ(test, -1, state.rt_runtime);
	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD, 1000000));

	KUNIT_ASSERT_EQ(
		test, 0,
		sched_rt_sysctl_read(SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD,
				     buffer, sizeof(buffer)));
	length = snprintf(expected, sizeof(expected), "%d\n", 1000000);
	KUNIT_ASSERT_GT(test, length, 0);
	KUNIT_EXPECT_STREQ(test, expected, buffer);

	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_RUNTIME, 1000000));
	KUNIT_ASSERT_EQ(
		test, 0,
		sched_rt_sysctl_read(SCHED_RT_SYSCTL_TEST_CALL_RT_RUNTIME,
				     buffer, sizeof(buffer)));
	length = snprintf(expected, sizeof(expected), "%d\n", 1000000);
	KUNIT_ASSERT_GT(test, length, 0);
	KUNIT_EXPECT_STREQ(test, expected, buffer);
}

static void sched_rt_sysctl_test_validation_rollback(struct kunit *test)
{
	struct sched_rt_sysctl_test_state before, after;

#ifdef CONFIG_RT_GROUP_SCHED
	struct sched_rt_sysctl_test_state *state;

	state = sched_rt_sysctl_test_guard(test);
	if (state->rt_group_enabled)
		KUNIT_ASSERT_EQ(test, 0,
				sched_group_set_rt_runtime(&root_task_group,
							   500000));
#else
	sched_rt_sysctl_test_guard(test);
#endif

	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_RUNTIME, 500000));
	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD, 500000));
	sched_rt_sysctl_state_test_snapshot(&before);

	KUNIT_EXPECT_LT(test,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD, 0),
			0);
	sched_rt_sysctl_state_test_snapshot(&after);
	sched_rt_sysctl_assert_state(test, &before);

	KUNIT_EXPECT_LT(
		test,
		sched_rt_sysctl_write_text(SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD,
					   "not-a-number\n"),
		0);
	sched_rt_sysctl_state_test_snapshot(&after);
	sched_rt_sysctl_assert_state(test, &before);

	KUNIT_EXPECT_LT(test,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD, 250000),
			0);
	sched_rt_sysctl_state_test_snapshot(&after);
	sched_rt_sysctl_assert_state(test, &before);

	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD, 750000));
	sched_rt_sysctl_state_test_snapshot(&after);
	KUNIT_EXPECT_EQ(test, 750000, after.rt_period);
	KUNIT_EXPECT_EQ(test, 500000, after.rt_runtime);
}

static void sched_rt_sysctl_test_rr_conversion(struct kunit *test)
{
	int default_jiffies = RR_TIMESLICE;
	int default_ms = jiffies_to_msecs(RR_TIMESLICE);
	char buffer[32];
	char expected[32];
	struct sched_rt_sysctl_test_state state;
	int length;

	sched_rt_sysctl_test_guard(test);

	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(SCHED_RT_SYSCTL_TEST_CALL_RR,
						  250));
	sched_rt_sysctl_state_test_snapshot(&state);
	KUNIT_EXPECT_EQ(test, 250, state.rr_sysctl_ms);
	KUNIT_EXPECT_EQ(test, (int)msecs_to_jiffies(250), state.rr_timeslice);

	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(SCHED_RT_SYSCTL_TEST_CALL_RR,
						  0));
	sched_rt_sysctl_state_test_snapshot(&state);
	KUNIT_EXPECT_EQ(test, default_ms, state.rr_sysctl_ms);
	KUNIT_EXPECT_EQ(test, default_jiffies, state.rr_timeslice);

	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(SCHED_RT_SYSCTL_TEST_CALL_RR,
						  -7));
	sched_rt_sysctl_state_test_snapshot(&state);
	KUNIT_EXPECT_EQ(test, default_ms, state.rr_sysctl_ms);
	KUNIT_EXPECT_EQ(test, default_jiffies, state.rr_timeslice);

	KUNIT_EXPECT_LT(test,
			sched_rt_sysctl_write_text(SCHED_RT_SYSCTL_TEST_CALL_RR,
						   "not-a-number\n"),
			0);
	sched_rt_sysctl_state_test_snapshot(&state);
	KUNIT_EXPECT_EQ(test, default_ms, state.rr_sysctl_ms);
	KUNIT_EXPECT_EQ(test, default_jiffies, state.rr_timeslice);

	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_read(SCHED_RT_SYSCTL_TEST_CALL_RR,
					     buffer, sizeof(buffer)));
	length = snprintf(expected, sizeof(expected), "%d\n", default_ms);
	KUNIT_ASSERT_GT(test, length, 0);
	KUNIT_EXPECT_STREQ(test, expected, buffer);
}

static bool
sched_rt_sysctl_worker_iteration(struct sched_rt_sysctl_worker *worker)
{
	if (worker->index & 1) {
		if (sched_rt_sysctl_write_int(
			    SCHED_RT_SYSCTL_TEST_CALL_RT_RUNTIME, -1))
			return false;
		if (sched_rt_sysctl_write_int(SCHED_RT_SYSCTL_TEST_CALL_RR,
					      100))
			return false;
	} else {
		if (sched_rt_sysctl_write_int(SCHED_RT_SYSCTL_TEST_CALL_RR,
					      100))
			return false;
		if (sched_rt_sysctl_write_int(
			    SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD, 1000000))
			return false;
	}

	return true;
}

static int sched_rt_sysctl_worker(void *data)
{
	struct sched_rt_sysctl_worker *worker = data;
	unsigned int loops;

	complete(&worker->started);
	for (loops = 0; loops < SCHED_RT_SYSCTL_ITERATIONS; loops++) {
		if (!sched_rt_sysctl_worker_iteration(worker)) {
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

static void sched_rt_sysctl_test_four_workers(struct kunit *test)
{
	struct sched_rt_sysctl_worker workers[SCHED_RT_SYSCTL_WORKERS];
	struct task_struct *tasks[SCHED_RT_SYSCTL_WORKERS];
	struct sched_rt_sysctl_test_state final;
	unsigned int index;

	if (num_online_cpus() < SCHED_RT_SYSCTL_WORKERS) {
		kunit_skip(
			test,
			"scheduler RT/RR sysctl concurrency requires four CPUs");
		return;
	}

	sched_rt_sysctl_test_guard(test);

	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_RUNTIME, -1));
	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD, 1000000));
	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(SCHED_RT_SYSCTL_TEST_CALL_RR,
						  100));

	for (index = 0; index < SCHED_RT_SYSCTL_WORKERS; index++) {
		init_completion(&workers[index].started);
		init_completion(&workers[index].finished);
		atomic_set(&workers[index].loops, 0);
		workers[index].ok = true;
		workers[index].index = index;
		tasks[index] = kthread_create(sched_rt_sysctl_worker,
					      &workers[index],
					      "sched-rt-sysctl-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
	}
	for (index = 0; index < SCHED_RT_SYSCTL_WORKERS; index++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[index]));
	for (index = 0; index < SCHED_RT_SYSCTL_WORKERS; index++)
		wait_for_completion(&workers[index].started);
	for (index = 0; index < SCHED_RT_SYSCTL_WORKERS; index++)
		wait_for_completion(&workers[index].finished);
	for (index = 0; index < SCHED_RT_SYSCTL_WORKERS; index++) {
		KUNIT_EXPECT_TRUE(test, workers[index].ok);
		KUNIT_ASSERT_EQ(test, 0, kthread_stop(tasks[index]));
		KUNIT_EXPECT_EQ(test, SCHED_RT_SYSCTL_ITERATIONS,
				atomic_read(&workers[index].loops));
	}

	sched_rt_sysctl_state_test_snapshot(&final);
	KUNIT_EXPECT_EQ(test, 1000000, final.rt_period);
	KUNIT_EXPECT_EQ(test, -1, final.rt_runtime);
	KUNIT_EXPECT_EQ(test, 100, final.rr_sysctl_ms);
	KUNIT_EXPECT_EQ(test, (int)msecs_to_jiffies(100), final.rr_timeslice);
}

#ifdef CONFIG_RUST_SCHED_RT_SYSCTL_STATE
static void sched_rt_sysctl_test_stage_order(struct kunit *test)
{
	const struct ctl_table *table;
	char buffer[32];

	sched_rt_sysctl_test_guard(test);

	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_RUNTIME, -1));
	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD, 2000000));

	table = sched_rt_sysctl_state_test_table(
		SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD);
	KUNIT_ASSERT_NOT_NULL(test, table);
	rust_sched_rt_sysctl_test_reset(table);
	KUNIT_ASSERT_EQ(
		test, 0,
		sched_rt_sysctl_read(SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD,
				     buffer, sizeof(buffer)));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RT_ENTRY));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RT_LOCK));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RT_DOMAINS_LOCK));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RT_SNAPSHOT));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RT_PARSE));
	KUNIT_EXPECT_EQ(test, 0U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RT_VALIDATE_RT));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RT_UNLOCK_DOMAINS));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RT_UNLOCK));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RT_REBUILD));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_RT_SYSCTL_STAGE_RT_COMPLETE,
			rust_sched_rt_sysctl_test_last_stage());

	table = sched_rt_sysctl_state_test_table(
		SCHED_RT_SYSCTL_TEST_CALL_RT_RUNTIME);
	KUNIT_ASSERT_NOT_NULL(test, table);
	rust_sched_rt_sysctl_test_reset(table);
	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_RUNTIME, -1));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RT_VALIDATE_RT));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RT_VALIDATE_DL));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RT_COMMIT));
	KUNIT_EXPECT_EQ(test, 0U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RT_ROLLBACK));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_RT_SYSCTL_STAGE_RT_COMPLETE,
			rust_sched_rt_sysctl_test_last_stage());

	table = sched_rt_sysctl_state_test_table(SCHED_RT_SYSCTL_TEST_CALL_RR);
	KUNIT_ASSERT_NOT_NULL(test, table);
	rust_sched_rt_sysctl_test_reset(table);
	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(SCHED_RT_SYSCTL_TEST_CALL_RR,
						  0));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RR_ENTRY));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RR_LOCK));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RR_PARSE));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RR_BRANCH));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RR_CONVERT));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RR_COMMIT));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RR_UNLOCK));
	KUNIT_EXPECT_EQ(test, 0U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RR_ROLLBACK));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_RT_SYSCTL_STAGE_RR_COMPLETE,
			rust_sched_rt_sysctl_test_last_stage());
}

static void sched_rt_sysctl_fail_rt(struct kunit *test, unsigned int failure)
{
	const struct ctl_table *table;
	struct sched_rt_sysctl_test_state before, after;

	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_RUNTIME, -1));
	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD, 1000000));
	sched_rt_sysctl_state_test_snapshot(&before);

	table = sched_rt_sysctl_state_test_table(
		SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD);
	KUNIT_ASSERT_NOT_NULL(test, table);
	rust_sched_rt_sysctl_test_reset(table);
	rust_sched_rt_sysctl_test_fail_next(failure);
	KUNIT_EXPECT_LT(test,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD, 2000000),
			0);
	KUNIT_EXPECT_EQ(test, 1U, rust_sched_rt_sysctl_test_failure_count());
	KUNIT_EXPECT_EQ(test, failure,
			rust_sched_rt_sysctl_test_last_failure());
	if (failure == RUST_SCHED_RT_SYSCTL_FAIL_ADMISSION) {
		KUNIT_EXPECT_EQ(test, RUST_SCHED_RT_SYSCTL_STAGE_RT_ROLLBACK,
				rust_sched_rt_sysctl_test_last_stage());
		KUNIT_EXPECT_EQ(
			test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RT_ROLLBACK));
	} else {
		KUNIT_EXPECT_EQ(test, RUST_SCHED_RT_SYSCTL_STAGE_RT_COMPLETE,
				rust_sched_rt_sysctl_test_last_stage());
		KUNIT_EXPECT_EQ(
			test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RT_ROLLBACK));
		KUNIT_EXPECT_EQ(test, 1U,
				rust_sched_rt_sysctl_test_count(
					RUST_SCHED_RT_SYSCTL_STAGE_RT_UNLOCK));
	}
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_rt_sysctl_test_should_fail(failure));
	sched_rt_sysctl_state_test_snapshot(&after);
	sched_rt_sysctl_assert_state(test, &before);

	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(
				SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD, 2000000));
	KUNIT_EXPECT_EQ(test, 1U, rust_sched_rt_sysctl_test_failure_count());
	sched_rt_sysctl_state_test_snapshot(&after);
	KUNIT_EXPECT_EQ(test, 2000000, after.rt_period);
	KUNIT_EXPECT_EQ(test, -1, after.rt_runtime);
}

static void sched_rt_sysctl_fail_rr(struct kunit *test, unsigned int failure,
				    int value)
{
	const struct ctl_table *table;
	struct sched_rt_sysctl_test_state before, after;

	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(SCHED_RT_SYSCTL_TEST_CALL_RR,
						  100));
	sched_rt_sysctl_state_test_snapshot(&before);

	table = sched_rt_sysctl_state_test_table(SCHED_RT_SYSCTL_TEST_CALL_RR);
	KUNIT_ASSERT_NOT_NULL(test, table);
	rust_sched_rt_sysctl_test_reset(table);
	rust_sched_rt_sysctl_test_fail_next(failure);
	KUNIT_EXPECT_LT(test,
			sched_rt_sysctl_write_int(SCHED_RT_SYSCTL_TEST_CALL_RR,
						  value),
			0);
	KUNIT_EXPECT_EQ(test, 1U, rust_sched_rt_sysctl_test_failure_count());
	KUNIT_EXPECT_EQ(test, failure,
			rust_sched_rt_sysctl_test_last_failure());
	if (failure == RUST_SCHED_RT_SYSCTL_FAIL_ADMISSION) {
		KUNIT_EXPECT_EQ(test, RUST_SCHED_RT_SYSCTL_STAGE_RR_ROLLBACK,
				rust_sched_rt_sysctl_test_last_stage());
	} else {
		KUNIT_EXPECT_EQ(test, RUST_SCHED_RT_SYSCTL_STAGE_RR_COMPLETE,
				rust_sched_rt_sysctl_test_last_stage());
		KUNIT_EXPECT_EQ(
			test, 1U,
			rust_sched_rt_sysctl_test_count(
				RUST_SCHED_RT_SYSCTL_STAGE_RR_ROLLBACK));
		KUNIT_EXPECT_EQ(test, 1U,
				rust_sched_rt_sysctl_test_count(
					RUST_SCHED_RT_SYSCTL_STAGE_RR_UNLOCK));
	}
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_rt_sysctl_test_should_fail(failure));
	sched_rt_sysctl_state_test_snapshot(&after);
	sched_rt_sysctl_assert_state(test, &before);

	KUNIT_ASSERT_EQ(test, 0,
			sched_rt_sysctl_write_int(SCHED_RT_SYSCTL_TEST_CALL_RR,
						  value));
	KUNIT_EXPECT_EQ(test, 1U, rust_sched_rt_sysctl_test_failure_count());
	sched_rt_sysctl_state_test_snapshot(&after);
	if (value <= 0) {
		KUNIT_EXPECT_EQ(test, jiffies_to_msecs(RR_TIMESLICE),
				after.rr_sysctl_ms);
		KUNIT_EXPECT_EQ(test, RR_TIMESLICE, after.rr_timeslice);
	} else {
		KUNIT_EXPECT_EQ(test, value, after.rr_sysctl_ms);
		KUNIT_EXPECT_EQ(test, (int)msecs_to_jiffies(value),
				after.rr_timeslice);
	}
}

static void sched_rt_sysctl_test_failure_rollback(struct kunit *test)
{
	sched_rt_sysctl_test_guard(test);

	sched_rt_sysctl_fail_rt(test, RUST_SCHED_RT_SYSCTL_FAIL_ADMISSION);
	sched_rt_sysctl_fail_rt(test, RUST_SCHED_RT_SYSCTL_FAIL_RT_PARSE);
	sched_rt_sysctl_fail_rt(test, RUST_SCHED_RT_SYSCTL_FAIL_RT_AFTER_RT);
	sched_rt_sysctl_fail_rt(test, RUST_SCHED_RT_SYSCTL_FAIL_RT_AFTER_DL);

	sched_rt_sysctl_fail_rr(test, RUST_SCHED_RT_SYSCTL_FAIL_ADMISSION, 250);
	sched_rt_sysctl_fail_rr(test, RUST_SCHED_RT_SYSCTL_FAIL_RR_BRANCH, 250);
	sched_rt_sysctl_fail_rr(test, RUST_SCHED_RT_SYSCTL_FAIL_RR_COMMIT, 0);
}
#endif

static struct kunit_case sched_rt_sysctl_state_cases[] = {
	KUNIT_CASE(sched_rt_sysctl_test_read_write),
	KUNIT_CASE(sched_rt_sysctl_test_validation_rollback),
	KUNIT_CASE(sched_rt_sysctl_test_rr_conversion),
	KUNIT_CASE(sched_rt_sysctl_test_four_workers),
#ifdef CONFIG_RUST_SCHED_RT_SYSCTL_STATE
	KUNIT_CASE(sched_rt_sysctl_test_stage_order),
	KUNIT_CASE(sched_rt_sysctl_test_failure_rollback),
#endif
	{}
};

static struct kunit_suite sched_rt_sysctl_state_suite = {
	.name = "sched-rt-sysctl-state",
	.test_cases = sched_rt_sysctl_state_cases,
};

kunit_test_suite(sched_rt_sysctl_state_suite);
