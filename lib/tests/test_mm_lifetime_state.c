// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/mm-rust.h>
#include <linux/sched.h>

#define MM_FLAGS_TEST_TIMEOUT_MS 30000
#define MM_FLAGS_TEST_WORKERS 4
#define MM_FLAGS_TEST_TOGGLE_UPDATES 2000
#define MM_FLAGS_TEST_EXCHANGE_ROUNDS 250

static bool mm_lifetime_state_test_wait_for(atomic_t *counter, int target)
{
	unsigned long deadline =
		jiffies + msecs_to_jiffies(MM_FLAGS_TEST_TIMEOUT_MS);

	while (atomic_read(counter) < target && time_before(jiffies, deadline))
		cond_resched();

	return atomic_read(counter) >= target;
}

static void mm_lifetime_state_test_idle_until_stopped(void)
{
	while (!kthread_should_stop()) {
		set_current_state(TASK_IDLE);
		if (!kthread_should_stop())
			schedule();
	}
	__set_current_state(TASK_RUNNING);
}

static struct mm_struct *mm_lifetime_state_test_alloc(struct kunit *test)
{
	struct mm_struct *mm = mm_alloc();

	KUNIT_ASSERT_NOT_NULL(test, mm);
	mm_flags_clear_all(mm);
	return mm;
}

static void mm_lifetime_state_test_basic(struct kunit *test)
{
	struct mm_struct *mm = mm_lifetime_state_test_alloc(test);

	KUNIT_EXPECT_FALSE(test, mm_flags_test(MMF_UNSTABLE, mm));
	mm_flags_set(MMF_UNSTABLE, mm);
	KUNIT_EXPECT_TRUE(test, mm_flags_test(MMF_UNSTABLE, mm));
	mm_flags_clear(MMF_UNSTABLE, mm);
	KUNIT_EXPECT_FALSE(test, mm_flags_test(MMF_UNSTABLE, mm));

	mmput(mm);
}

static void mm_lifetime_state_test_atomic_exchange(struct kunit *test)
{
	struct mm_struct *mm = mm_lifetime_state_test_alloc(test);

	KUNIT_EXPECT_FALSE(test, mm_flags_test_and_set(MMF_OOM_SKIP, mm));
	KUNIT_EXPECT_TRUE(test, mm_flags_test_and_set(MMF_OOM_SKIP, mm));
	KUNIT_EXPECT_TRUE(test, mm_flags_test(MMF_OOM_SKIP, mm));
	KUNIT_EXPECT_TRUE(test, mm_flags_test_and_clear(MMF_OOM_SKIP, mm));
	KUNIT_EXPECT_FALSE(test, mm_flags_test_and_clear(MMF_OOM_SKIP, mm));
	KUNIT_EXPECT_FALSE(test, mm_flags_test(MMF_OOM_SKIP, mm));

	mmput(mm);
}

static void mm_lifetime_state_test_clear_all(struct kunit *test)
{
	struct mm_struct *mm = mm_lifetime_state_test_alloc(test);
	unsigned int flag;

	for (flag = 0; flag < NUM_MM_FLAG_BITS; flag++)
		mm_flags_set(flag, mm);
	for (flag = 0; flag < NUM_MM_FLAG_BITS; flag++)
		KUNIT_EXPECT_TRUE(test, mm_flags_test(flag, mm));

	mm_flags_clear_all(mm);
	for (flag = 0; flag < NUM_MM_FLAG_BITS; flag++)
		KUNIT_EXPECT_FALSE(test, mm_flags_test(flag, mm));

	mmput(mm);
}

static void mm_lifetime_state_test_real_lifetime(struct kunit *test)
{
	struct mm_struct *mm = mm_lifetime_state_test_alloc(test);

	mmget(mm);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&mm->mm_users));
	mm_flags_set(MMF_UNSTABLE, mm);

	mmput(mm);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&mm->mm_users));
	KUNIT_EXPECT_TRUE(test, mm_flags_test(MMF_UNSTABLE, mm));

	mm_flags_clear(MMF_UNSTABLE, mm);
	mmput(mm);
}

#ifdef CONFIG_RUST_MM_LIFETIME_STATE
static void mm_lifetime_state_test_stage_order(struct kunit *test)
{
	struct mm_struct *mm = mm_lifetime_state_test_alloc(test);
	unsigned int stage;

	rust_mm_lifetime_state_test_reset();
	KUNIT_EXPECT_FALSE(test, mm_flags_test(MMF_UNSTABLE, mm));
	KUNIT_EXPECT_FALSE(test, mm_flags_test_and_set(MMF_UNSTABLE, mm));
	mm_flags_set(MMF_UNSTABLE, mm);
	mm_flags_clear(MMF_UNSTABLE, mm);
	KUNIT_EXPECT_FALSE(test, mm_flags_test_and_clear(MMF_UNSTABLE, mm));
	mm_flags_clear_all(mm);

	for (stage = 0; stage < RUST_MM_LIFETIME_STATE_STAGE_COUNT; stage++)
		KUNIT_EXPECT_EQ(test, 1,
				rust_mm_lifetime_state_test_count(stage));
	stage = RUST_MM_LIFETIME_STATE_STAGE_COUNT;
	KUNIT_EXPECT_EQ(test, 0, rust_mm_lifetime_state_test_count(stage));

	mmput(mm);
}

static void mm_lifetime_state_test_failure_injection(struct kunit *test)
{
	struct mm_struct *mm = mm_lifetime_state_test_alloc(test);
	unsigned int stage;

	rust_mm_lifetime_state_test_reset();
	stage = RUST_MM_LIFETIME_STATE_STAGE_TEST_RETURN;
	rust_mm_lifetime_state_test_fail_next(stage);
	KUNIT_EXPECT_FALSE(test, mm_flags_test(MMF_UNSTABLE, mm));
	KUNIT_EXPECT_EQ(test, 1, rust_mm_lifetime_state_test_failure_count());

	stage = RUST_MM_LIFETIME_STATE_STAGE_TEST_AND_SET_RETURN;
	rust_mm_lifetime_state_test_fail_next(stage);
	KUNIT_EXPECT_FALSE(test, mm_flags_test_and_set(MMF_OOM_SKIP, mm));
	KUNIT_EXPECT_TRUE(test, mm_flags_test(MMF_OOM_SKIP, mm));
	KUNIT_EXPECT_EQ(test, 2, rust_mm_lifetime_state_test_failure_count());

	mm_flags_clear(MMF_OOM_SKIP, mm);
	mmput(mm);
}
#endif

struct mm_flags_toggle_worker {
	struct mm_struct *mm;
	struct task_struct *task;
	atomic_t ready;
	atomic_t start;
	atomic_t done;
	atomic_t failures;
	unsigned int flag;
};

static int mm_flags_toggle_worker(void *data)
{
	struct mm_flags_toggle_worker *worker = data;
	unsigned int iteration;

	atomic_inc(&worker->ready);
	while (!atomic_read(&worker->start)) {
		if (kthread_should_stop())
			return 0;
		cpu_relax();
	}

	for (iteration = 0; iteration < MM_FLAGS_TEST_TOGGLE_UPDATES;
	     iteration++) {
		mm_flags_set(worker->flag, worker->mm);
		if (!mm_flags_test(worker->flag, worker->mm))
			atomic_inc(&worker->failures);
		if (!mm_flags_test_and_clear(worker->flag, worker->mm))
			atomic_inc(&worker->failures);

		mm_flags_set(worker->flag, worker->mm);
		mm_flags_clear(worker->flag, worker->mm);
		if (mm_flags_test(worker->flag, worker->mm))
			atomic_inc(&worker->failures);
	}

	atomic_inc(&worker->done);
	mm_lifetime_state_test_idle_until_stopped();
	return 0;
}

static void mm_lifetime_state_test_concurrent_toggle(struct kunit *test)
{
	struct mm_flags_toggle_worker workers[MM_FLAGS_TEST_WORKERS];
	struct mm_struct *mm;
	int failures = 0;
	int created = 0;
	int i;

	if (num_online_cpus() < 2)
		kunit_skip(test,
			   "concurrent flag updates need two online CPUs");

	mm = mm_lifetime_state_test_alloc(test);
	memset(workers, 0, sizeof(workers));
	for (i = 0; i < MM_FLAGS_TEST_WORKERS; i++) {
		workers[i].mm = mm;
		workers[i].flag = i;
		atomic_set(&workers[i].ready, 0);
		atomic_set(&workers[i].start, 0);
		atomic_set(&workers[i].done, 0);
		atomic_set(&workers[i].failures, 0);
		workers[i].task = kthread_run(mm_flags_toggle_worker,
					      &workers[i], "mmflags-%d", i);
		if (IS_ERR(workers[i].task)) {
			workers[i].task = NULL;
			break;
		}
		created++;
	}

	if (created != MM_FLAGS_TEST_WORKERS) {
		for (i = 0; i < created; i++) {
			atomic_set(&workers[i].start, 1);
			kthread_stop(workers[i].task);
		}
		mmput(mm);
		KUNIT_FAIL(test, "failed to create all flag workers");
		return;
	}

	for (i = 0; i < MM_FLAGS_TEST_WORKERS; i++)
		if (!mm_lifetime_state_test_wait_for(&workers[i].ready, 1))
			break;
	if (i != MM_FLAGS_TEST_WORKERS) {
		for (i = 0; i < MM_FLAGS_TEST_WORKERS; i++)
			kthread_stop(workers[i].task);
		mmput(mm);
		KUNIT_FAIL(test, "flag workers did not become ready");
		return;
	}

	for (i = 0; i < MM_FLAGS_TEST_WORKERS; i++)
		atomic_set(&workers[i].start, 1);
	for (i = 0; i < MM_FLAGS_TEST_WORKERS; i++)
		if (!mm_lifetime_state_test_wait_for(&workers[i].done, 1))
			break;
	if (i != MM_FLAGS_TEST_WORKERS) {
		for (i = 0; i < MM_FLAGS_TEST_WORKERS; i++)
			kthread_stop(workers[i].task);
		mmput(mm);
		KUNIT_FAIL(test, "flag workers did not complete");
		return;
	}

	for (i = 0; i < MM_FLAGS_TEST_WORKERS; i++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(workers[i].task));
		failures += atomic_read(&workers[i].failures);
		KUNIT_EXPECT_FALSE(test, mm_flags_test(workers[i].flag, mm));
	}

	mm_flags_clear_all(mm);
	KUNIT_EXPECT_EQ(test, 0, failures);
	mmput(mm);
}

struct mm_flags_exchange_worker {
	struct mm_struct *mm;
	struct task_struct *task;
	atomic_t *round;
	atomic_t *ready;
	atomic_t *set_done;
	atomic_t *round_done;
	atomic_t *set_wins;
	atomic_t *clear_wins;
};

static int mm_flags_exchange_worker(void *data)
{
	struct mm_flags_exchange_worker *worker = data;
	unsigned int round;

	for (round = 1; round <= MM_FLAGS_TEST_EXCHANGE_ROUNDS; round++) {
		while (atomic_read(worker->round) != round) {
			if (kthread_should_stop())
				return 0;
			cpu_relax();
		}

		atomic_inc(worker->ready);
		if (!mm_lifetime_state_test_wait_for(worker->ready,
						     MM_FLAGS_TEST_WORKERS)) {
			mm_lifetime_state_test_idle_until_stopped();
			return -EINTR;
		}

		if (!mm_flags_test_and_set(MMF_UNSTABLE, worker->mm))
			atomic_inc(worker->set_wins);
		atomic_inc(worker->set_done);
		if (!mm_lifetime_state_test_wait_for(worker->set_done,
						     MM_FLAGS_TEST_WORKERS)) {
			mm_lifetime_state_test_idle_until_stopped();
			return -EINTR;
		}

		if (mm_flags_test_and_clear(MMF_UNSTABLE, worker->mm))
			atomic_inc(worker->clear_wins);
		atomic_inc(worker->round_done);
	}

	mm_lifetime_state_test_idle_until_stopped();
	return 0;
}

static void mm_lifetime_state_test_exchange_stress(struct kunit *test)
{
	struct mm_flags_exchange_worker workers[MM_FLAGS_TEST_WORKERS];
	atomic_t round = ATOMIC_INIT(0);
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t set_done = ATOMIC_INIT(0);
	atomic_t round_done = ATOMIC_INIT(0);
	atomic_t set_wins = ATOMIC_INIT(0);
	atomic_t clear_wins = ATOMIC_INIT(0);
	struct mm_struct *mm;
	unsigned int iteration;
	int created = 0;
	int ret;
	int i;

	if (num_online_cpus() < 2)
		kunit_skip(test,
			   "atomic exchange stress needs two online CPUs");

	mm = mm_lifetime_state_test_alloc(test);
	memset(workers, 0, sizeof(workers));
	for (i = 0; i < MM_FLAGS_TEST_WORKERS; i++) {
		workers[i].mm = mm;
		workers[i].round = &round;
		workers[i].ready = &ready;
		workers[i].set_done = &set_done;
		workers[i].round_done = &round_done;
		workers[i].set_wins = &set_wins;
		workers[i].clear_wins = &clear_wins;
		workers[i].task = kthread_run(mm_flags_exchange_worker,
					      &workers[i],
					      "mmflags-exchange-%d", i);
		if (IS_ERR(workers[i].task)) {
			workers[i].task = NULL;
			break;
		}
		created++;
	}

	if (created != MM_FLAGS_TEST_WORKERS) {
		for (i = 0; i < created; i++)
			kthread_stop(workers[i].task);
		mmput(mm);
		KUNIT_FAIL(test, "failed to create all exchange workers");
		return;
	}

	for (iteration = 1; iteration <= MM_FLAGS_TEST_EXCHANGE_ROUNDS;
	     iteration++) {
		atomic_set(&ready, 0);
		atomic_set(&set_done, 0);
		atomic_set(&round_done, 0);
		atomic_set(&round, iteration);
		if (!mm_lifetime_state_test_wait_for(&round_done,
						     MM_FLAGS_TEST_WORKERS))
			break;
	}

	for (i = 0; i < MM_FLAGS_TEST_WORKERS; i++) {
		ret = kthread_stop(workers[i].task);
		KUNIT_EXPECT_TRUE(test, ret == 0 || ret == -EINTR);
	}

	KUNIT_EXPECT_EQ(test, MM_FLAGS_TEST_EXCHANGE_ROUNDS, iteration - 1);
	KUNIT_EXPECT_EQ(test, MM_FLAGS_TEST_EXCHANGE_ROUNDS,
			atomic_read(&set_wins));
	KUNIT_EXPECT_EQ(test, MM_FLAGS_TEST_EXCHANGE_ROUNDS,
			atomic_read(&clear_wins));
	KUNIT_EXPECT_FALSE(test, mm_flags_test(MMF_UNSTABLE, mm));
	mmput(mm);
}

static struct kunit_case mm_lifetime_state_test_cases[] = {
	KUNIT_CASE(mm_lifetime_state_test_basic),
	KUNIT_CASE(mm_lifetime_state_test_atomic_exchange),
	KUNIT_CASE(mm_lifetime_state_test_clear_all),
	KUNIT_CASE(mm_lifetime_state_test_real_lifetime),
#ifdef CONFIG_RUST_MM_LIFETIME_STATE
	KUNIT_CASE(mm_lifetime_state_test_stage_order),
	KUNIT_CASE(mm_lifetime_state_test_failure_injection),
#endif
	KUNIT_CASE(mm_lifetime_state_test_concurrent_toggle),
	KUNIT_CASE(mm_lifetime_state_test_exchange_stress),
	{}
};

static struct kunit_suite mm_lifetime_state_test_suite = {
	.name = "mm_lifetime_state",
	.test_cases = mm_lifetime_state_test_cases,
};

kunit_test_suite(mm_lifetime_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for address-space flag state");
MODULE_LICENSE("GPL");
