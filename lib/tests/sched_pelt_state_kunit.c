// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/math64.h>
#include <linux/sched.h>
#include <linux/sched-rust.h>

#define PELT_WORKERS 4
#define PELT_REPEATS 4
#define PELT_PERIOD_NS (1024ULL * 1024ULL)

struct sched_pelt_state_worker {
	struct completion started;
	atomic_t loops;
};

static int sched_pelt_state_worker_fn(void *data)
{
	struct sched_pelt_state_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		cond_resched();
		atomic_inc(&worker->loops);
	}

	return 0;
}

static void
sched_pelt_state_start_workers(struct kunit *test,
			       struct sched_pelt_state_worker *workers,
			       struct task_struct **tasks, int count)
{
	int index;

	for (index = 0; index < count; index++) {
		init_completion(&workers[index].started);
		atomic_set(&workers[index].loops, 0);
		tasks[index] = kthread_create(sched_pelt_state_worker_fn,
					      &workers[index],
					      "sched-pelt-worker");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[index]);
	}
	for (index = 0; index < count; index++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[index]));
	for (index = 0; index < count; index++)
		wait_for_completion(&workers[index].started);
	for (index = 0; index < count; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[index]));
		KUNIT_EXPECT_GT(test, atomic_read(&workers[index].loops), 0);
	}
}

static void sched_pelt_state_real_task(struct kunit *test)
{
	struct sched_pelt_state_worker worker;
	struct task_struct *task;

#ifdef CONFIG_RUST_SCHED_PELT_STATE
	rust_sched_pelt_state_test_reset();
#endif
	sched_pelt_state_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_PELT_STATE
	KUNIT_EXPECT_GT(test,
			rust_sched_pelt_state_test_count(
				RUST_SCHED_PELT_STATE_ENTRY_ENTITY,
				RUST_SCHED_PELT_STATE_STAGE_ENTRY),
			0);
	KUNIT_EXPECT_GT(test,
			rust_sched_pelt_state_test_count(
				RUST_SCHED_PELT_STATE_ENTRY_CFS,
				RUST_SCHED_PELT_STATE_STAGE_ENTRY),
			0);
	KUNIT_EXPECT_GT(test,
			rust_sched_pelt_state_test_count(
				RUST_SCHED_PELT_STATE_ENTRY_INIT,
				RUST_SCHED_PELT_STATE_STAGE_ENTRY),
			0);
	KUNIT_EXPECT_EQ(test, 0, rust_sched_pelt_state_test_failure_count());
#endif
}

static void sched_pelt_state_concurrent(struct kunit *test)
{
	struct sched_pelt_state_worker workers[PELT_WORKERS];
	struct task_struct *tasks[PELT_WORKERS];

#ifdef CONFIG_RUST_SCHED_PELT_STATE
	rust_sched_pelt_state_test_reset();
#endif
	sched_pelt_state_start_workers(test, workers, tasks,
				       ARRAY_SIZE(workers));
#ifdef CONFIG_RUST_SCHED_PELT_STATE
	KUNIT_EXPECT_GE(test,
			rust_sched_pelt_state_test_count(
				RUST_SCHED_PELT_STATE_ENTRY_ENTITY,
				RUST_SCHED_PELT_STATE_STAGE_ENTRY),
			PELT_WORKERS);
	KUNIT_EXPECT_GT(test,
			rust_sched_pelt_state_test_count(
				RUST_SCHED_PELT_STATE_ENTRY_CFS,
				RUST_SCHED_PELT_STATE_STAGE_ENTRY),
			0);
	KUNIT_EXPECT_EQ(test, 0, rust_sched_pelt_state_test_failure_count());
#endif
}

static void sched_pelt_state_repeat(struct kunit *test)
{
	struct sched_pelt_state_worker worker;
	struct task_struct *task;
	int round;

#ifdef CONFIG_RUST_SCHED_PELT_STATE
	rust_sched_pelt_state_test_reset();
#endif
	for (round = 0; round < PELT_REPEATS; round++)
		sched_pelt_state_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_PELT_STATE
	KUNIT_EXPECT_GE(test,
			rust_sched_pelt_state_test_count(
				RUST_SCHED_PELT_STATE_ENTRY_INIT,
				RUST_SCHED_PELT_STATE_STAGE_ENTRY),
			PELT_REPEATS);
#endif
}

#ifdef CONFIG_RUST_SCHED_PELT_STATE
static void sched_pelt_state_seed(struct rust_sched_pelt_test_state *state)
{
	memset(state, 0, sizeof(*state));
	state->last_update_time = 0;
	state->load_sum = 100;
	state->runnable_sum = 200;
	state->util_sum = 300;
	state->period_contrib = 900;
	state->load_avg = 10;
	state->runnable_avg = 20;
	state->util_avg = 30;
}

static void sched_pelt_state_decay(struct kunit *test)
{
	u32 period;

	for (period = 0; period < RUST_SCHED_PELT_LOAD_AVG_PERIOD; period++) {
		u32 coefficient =
			sched_pelt_state_test_decay_coefficient(period);
		u64 expected = mul_u64_u32_shr(1000000, coefficient, 32);

		KUNIT_EXPECT_EQ(test, expected,
				rust_sched_pelt_state_test_decay(1000000,
								 period));
	}
	KUNIT_EXPECT_EQ(test, 999ULL,
			rust_sched_pelt_state_test_decay(1000, 0));
	KUNIT_EXPECT_EQ(test, 499ULL,
			rust_sched_pelt_state_test_decay(1000, 32));
	KUNIT_EXPECT_EQ(test, 0ULL,
			rust_sched_pelt_state_test_decay(U64_MAX, 32 * 63 + 1));
}

static void sched_pelt_state_update_boundaries(struct kunit *test)
{
	struct rust_sched_pelt_test_state state, original;
	u32 result;

	memset(&state, 0, sizeof(state));
	state.load_sum = 100;
	state.runnable_sum = 200;
	state.util_sum = 300;
	state.load_avg = 10;
	state.runnable_avg = 20;
	state.util_avg = 30;
	original = state;

	result = rust_sched_pelt_state_test_update(
		&state, 512, 1024, 1, 1, true, 1024,
		RUST_SCHED_PELT_STATE_ENTRY_ENTITY);
	KUNIT_EXPECT_EQ(test, 0, result);
	KUNIT_EXPECT_EQ(test, 0, memcmp(&state, &original, sizeof(state)));

	state.last_update_time = 1000;
	result = rust_sched_pelt_state_test_update(
		&state, 500, 1024, 1, 1, true, 1024,
		RUST_SCHED_PELT_STATE_ENTRY_ENTITY);
	KUNIT_EXPECT_EQ(test, 0, result);
	KUNIT_EXPECT_EQ(test, 500ULL, state.last_update_time);
	KUNIT_EXPECT_EQ(test, 100ULL, state.load_sum);
	KUNIT_EXPECT_EQ(test, 200ULL, state.runnable_sum);
	KUNIT_EXPECT_EQ(test, 300U, state.util_sum);

	memset(&state, 0, sizeof(state));
	result = rust_sched_pelt_state_test_update(
		&state, 1536, 1024, 1, 1, true, 1024,
		RUST_SCHED_PELT_STATE_ENTRY_ENTITY);
	KUNIT_EXPECT_EQ(test, 0, result);
	KUNIT_EXPECT_EQ(test, 1024ULL, state.last_update_time);
	KUNIT_EXPECT_EQ(test, 1024ULL, state.load_sum);
	KUNIT_EXPECT_EQ(test, 1024ULL, state.runnable_sum);
	KUNIT_EXPECT_EQ(test, 1024U, state.util_sum);
	KUNIT_EXPECT_EQ(test, 1U, state.period_contrib);

	result = rust_sched_pelt_state_test_update(
		&state, PELT_PERIOD_NS, 0, 10, 1, true, 1024,
		RUST_SCHED_PELT_STATE_ENTRY_BLOCKED);
	KUNIT_EXPECT_EQ(test, 1, result);
	KUNIT_EXPECT_EQ(test, PELT_PERIOD_NS, state.last_update_time);
	KUNIT_EXPECT_EQ(test, 1002ULL, state.load_sum);
	KUNIT_EXPECT_EQ(test, 1002ULL, state.runnable_sum);
	KUNIT_EXPECT_EQ(test, 1002U, state.util_sum);
	KUNIT_EXPECT_EQ(test, 0U, state.period_contrib);
}

static void sched_pelt_state_update_period(struct kunit *test)
{
	struct rust_sched_pelt_test_state state;
	u32 result;

	sched_pelt_state_seed(&state);
	result = rust_sched_pelt_state_test_update(
		&state, 327680, 1024, 1, 1, true, 1024,
		RUST_SCHED_PELT_STATE_ENTRY_ENTITY);
	KUNIT_EXPECT_EQ(test, 1, result);
	KUNIT_EXPECT_EQ(test, 327680ULL, state.last_update_time);
	KUNIT_EXPECT_EQ(test, 324705ULL, state.load_sum);
	KUNIT_EXPECT_EQ(test, 324803ULL, state.runnable_sum);
	KUNIT_EXPECT_EQ(test, 324901U, state.util_sum);
	KUNIT_EXPECT_EQ(test, 196U, state.period_contrib);
	KUNIT_EXPECT_EQ(test, 7087UL, state.load_avg);
	KUNIT_EXPECT_EQ(test, 6UL, state.runnable_avg);
	KUNIT_EXPECT_EQ(test, 6UL, state.util_avg);
}

static void sched_pelt_state_init(struct kunit *test)
{
	unsigned long expected = rust_helper_sched_pelt_scale_load_down(2048);

	KUNIT_EXPECT_EQ(test, expected,
			rust_sched_pelt_state_test_init(true, 2048));
	KUNIT_EXPECT_EQ(test, 0UL,
			rust_sched_pelt_state_test_init(false, 2048));
}

static void sched_pelt_state_post_init(struct kunit *test)
{
	struct rust_sched_pelt_test_post_init result;

	result = rust_sched_pelt_state_test_post_init(false, 0, 0, 1024, 1024,
						      4096);
	KUNIT_EXPECT_EQ(test, 4096ULL, result.last_update_time);
	KUNIT_EXPECT_EQ(test, 0UL, result.util_avg);
	KUNIT_EXPECT_EQ(test, 0UL, result.runnable_avg);

	result = rust_sched_pelt_state_test_post_init(true, 0, 0, 1024, 1024,
						      4096);
	KUNIT_EXPECT_EQ(test, 0ULL, result.last_update_time);
	KUNIT_EXPECT_EQ(test, 512UL, result.util_avg);
	KUNIT_EXPECT_EQ(test, 512UL, result.runnable_avg);

	result = rust_sched_pelt_state_test_post_init(true, 800, 700, 100, 1024,
						      4096);
	KUNIT_EXPECT_EQ(test, 112UL, result.util_avg);
	KUNIT_EXPECT_EQ(test, 112UL, result.runnable_avg);

	result = rust_sched_pelt_state_test_post_init(true, 1024, 700, 100,
						      1024, 4096);
	KUNIT_EXPECT_EQ(test, 0UL, result.util_avg);
	KUNIT_EXPECT_EQ(test, 0UL, result.runnable_avg);
}

static void sched_pelt_state_direct_rollback(struct kunit *test)
{
	struct sched_entity se, original;
	int result;

	memset(&se, 0, sizeof(se));
	se.load.weight = 2048;
	se.avg.last_update_time = 0;
	se.avg.load_sum = 100;
	se.avg.runnable_sum = 200;
	se.avg.util_sum = 300;
	se.avg.period_contrib = 900;
	se.avg.load_avg = 10;
	se.avg.runnable_avg = 20;
	se.avg.util_avg = 30;
	original = se;

	rust_sched_pelt_state_test_reset();
	rust_sched_pelt_state_test_fail_next(
		RUST_SCHED_PELT_STATE_ENTRY_BLOCKED,
		RUST_SCHED_PELT_STATE_STAGE_PROGRESS);
	result = __update_load_avg_blocked_se(327680, &se);
	KUNIT_EXPECT_EQ(test, 0, result);
	KUNIT_EXPECT_EQ(test, 0, memcmp(&se, &original, sizeof(se)));
	KUNIT_EXPECT_EQ(test, 1, rust_sched_pelt_state_test_failure_count());
	KUNIT_EXPECT_GT(test,
			rust_sched_pelt_state_test_count(
				RUST_SCHED_PELT_STATE_ENTRY_BLOCKED,
				RUST_SCHED_PELT_STATE_STAGE_ROLLBACK),
			0);

	rust_sched_pelt_state_test_reset();
	result = __update_load_avg_blocked_se(327680, &se);
	KUNIT_EXPECT_EQ(test, 1, result);
	KUNIT_EXPECT_EQ(test, 327680ULL, se.avg.last_update_time);
	KUNIT_EXPECT_EQ(test, 196U, se.avg.period_contrib);
	KUNIT_EXPECT_EQ(test, 97ULL, se.avg.load_sum);
	KUNIT_EXPECT_EQ(test, 195ULL, se.avg.runnable_sum);
	KUNIT_EXPECT_EQ(test, 293U, se.avg.util_sum);
	KUNIT_EXPECT_EQ(test, 0UL, se.avg.load_avg);
	KUNIT_EXPECT_EQ(test, 0UL, se.avg.runnable_avg);
	KUNIT_EXPECT_EQ(test, 0UL, se.avg.util_avg);
	KUNIT_EXPECT_EQ(test, 0, rust_sched_pelt_state_test_failure_count());
	KUNIT_EXPECT_GT(test,
			rust_sched_pelt_state_test_count(
				RUST_SCHED_PELT_STATE_ENTRY_BLOCKED,
				RUST_SCHED_PELT_STATE_STAGE_COMPLETE),
			0);
}

static void sched_pelt_state_failure_matrix(struct kunit *test)
{
	u32 entry;
	u32 stage;

	for (entry = RUST_SCHED_PELT_STATE_ENTRY_BLOCKED;
	     entry <= RUST_SCHED_PELT_STATE_ENTRY_COUNT; entry++) {
		for (stage = RUST_SCHED_PELT_STATE_STAGE_ENTRY;
		     stage <= RUST_SCHED_PELT_STATE_STAGE_PROGRESS; stage++) {
			struct rust_sched_pelt_test_state state;
			struct rust_sched_pelt_test_state original;

			rust_sched_pelt_state_test_reset();
			KUNIT_EXPECT_TRUE(
				test, rust_sched_pelt_state_test_state_clear());
			rust_sched_pelt_state_test_fail_next(entry, stage);
			KUNIT_EXPECT_FALSE(
				test, rust_sched_pelt_state_test_state_clear());

			if (entry <= RUST_SCHED_PELT_STATE_ENTRY_OTHER) {
				sched_pelt_state_seed(&state);
				original = state;
				KUNIT_EXPECT_EQ(
					test, 0,
					rust_sched_pelt_state_test_update(
						&state, 327680, 1024, 1, 1,
						true, 1024, entry));
				KUNIT_EXPECT_EQ(test, 0,
						memcmp(&state, &original,
						       sizeof(state)));
			} else if (entry == RUST_SCHED_PELT_STATE_ENTRY_INIT) {
				KUNIT_EXPECT_EQ(test, 0UL,
						rust_sched_pelt_state_test_init(
							true, 2048));
			} else {
				struct rust_sched_pelt_test_post_init result =
					rust_sched_pelt_state_test_post_init(
						true, 0, 0, 1024, 1024, 4096);

				KUNIT_EXPECT_EQ(test, 0ULL,
						result.last_update_time);
				KUNIT_EXPECT_EQ(test, 0UL, result.util_avg);
				KUNIT_EXPECT_EQ(test, 0UL, result.runnable_avg);
			}

			KUNIT_EXPECT_EQ(
				test, 1,
				rust_sched_pelt_state_test_failure_count());
			KUNIT_EXPECT_GT(
				test,
				rust_sched_pelt_state_test_count(
					entry,
					RUST_SCHED_PELT_STATE_STAGE_ROLLBACK),
				0);
		}
	}
}

static void sched_pelt_state_stage_order(struct kunit *test)
{
	u32 entry;

	rust_sched_pelt_state_test_reset();
	rust_sched_pelt_state_test_observe_all();
	for (entry = RUST_SCHED_PELT_STATE_ENTRY_BLOCKED;
	     entry <= RUST_SCHED_PELT_STATE_ENTRY_COUNT; entry++) {
		KUNIT_EXPECT_GT(test,
				rust_sched_pelt_state_test_count(
					entry,
					RUST_SCHED_PELT_STATE_STAGE_ENTRY),
				0);
		KUNIT_EXPECT_GT(test,
				rust_sched_pelt_state_test_count(
					entry,
					RUST_SCHED_PELT_STATE_STAGE_PROGRESS),
				0);
		KUNIT_EXPECT_GT(test,
				rust_sched_pelt_state_test_count(
					entry,
					RUST_SCHED_PELT_STATE_STAGE_COMPLETE),
				0);
		KUNIT_EXPECT_EQ(test,
				rust_sched_pelt_state_test_count(
					entry,
					RUST_SCHED_PELT_STATE_STAGE_ROLLBACK),
				0);
	}
	KUNIT_EXPECT_EQ(test, 0, rust_sched_pelt_state_test_failure_count());
}
#endif

static struct kunit_case sched_pelt_state_cases[] = {
	KUNIT_CASE(sched_pelt_state_real_task),
	KUNIT_CASE(sched_pelt_state_concurrent),
	KUNIT_CASE(sched_pelt_state_repeat),
#ifdef CONFIG_RUST_SCHED_PELT_STATE
	KUNIT_CASE(sched_pelt_state_decay),
	KUNIT_CASE(sched_pelt_state_update_boundaries),
	KUNIT_CASE(sched_pelt_state_update_period),
	KUNIT_CASE(sched_pelt_state_init),
	KUNIT_CASE(sched_pelt_state_post_init),
	KUNIT_CASE(sched_pelt_state_direct_rollback),
	KUNIT_CASE(sched_pelt_state_failure_matrix),
	KUNIT_CASE(sched_pelt_state_stage_order),
#endif
	{}
};

static struct kunit_suite sched_pelt_state_suite = {
	.name = "sched_pelt_state",
	.test_cases = sched_pelt_state_cases,
};

kunit_test_suite(sched_pelt_state_suite);
