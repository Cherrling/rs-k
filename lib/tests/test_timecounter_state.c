// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/irqflags.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/smp.h>
#include <linux/spinlock.h>
#include <linux/timecounter-state-rust.h>
#include <linux/timecounter.h>

#define TIMECOUNTER_TEST_WORKERS 4
#define TIMECOUNTER_TEST_ROUNDS 64
#define TIMECOUNTER_TEST_TIMEOUT (10 * HZ)

struct timecounter_test_counter {
	struct cyclecounter cc;
	atomic64_t cycles;
	atomic_t read_calls;
};

struct timecounter_test_worker {
	struct timecounter_test_workers *workers;
	struct completion started;
	struct completion done;
	unsigned int expected_cpu;
	atomic_t result;
	atomic_t loops;
};

struct timecounter_test_workers {
	raw_spinlock_t lock;
	struct timecounter tc;
	struct timecounter_test_counter counter;
	struct completion gate;
	struct timecounter_test_worker workers[TIMECOUNTER_TEST_WORKERS];
	struct task_struct *tasks[TIMECOUNTER_TEST_WORKERS];
	bool task_refs[TIMECOUNTER_TEST_WORKERS];
};

static const char *const timecounter_test_worker_names[] = {
	"timecounter-worker-0",
	"timecounter-worker-1",
	"timecounter-worker-2",
	"timecounter-worker-3",
};

static struct timecounter_test_counter *
timecounter_test_from_cc(struct cyclecounter *cc)
{
	return container_of(cc, struct timecounter_test_counter, cc);
}

static u64 timecounter_test_read_cycles(struct cyclecounter *cc)
{
	struct timecounter_test_counter *counter = timecounter_test_from_cc(cc);

	atomic_inc(&counter->read_calls);
	return atomic64_read(&counter->cycles);
}

static void
timecounter_test_counter_init(struct timecounter_test_counter *counter,
			      u64 mask, u32 mult, u32 shift, u64 cycles)
{
	memset(counter, 0, sizeof(*counter));
	counter->cc.read = timecounter_test_read_cycles;
	counter->cc.mask = mask;
	counter->cc.mult = mult;
	counter->cc.shift = shift;
	atomic64_set(&counter->cycles, cycles);
	atomic_set(&counter->read_calls, 0);
}

static void timecounter_state_test_init_read(struct kunit *test)
{
	struct timecounter_test_counter counter;
	struct timecounter tc;

	timecounter_test_counter_init(&counter, 0xff, 3, 2, 100);
	timecounter_init(&tc, &counter.cc, 1000);

	KUNIT_EXPECT_PTR_EQ(test, &counter.cc, tc.cc);
	KUNIT_EXPECT_EQ(test, U64_C(100), tc.cycle_last);
	KUNIT_EXPECT_EQ(test, U64_C(1000), tc.nsec);
	KUNIT_EXPECT_EQ(test, U64_C(3), tc.mask);
	KUNIT_EXPECT_EQ(test, U64_C(0), tc.frac);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&counter.read_calls));

	atomic64_set(&counter.cycles, 110);
	KUNIT_EXPECT_EQ(test, U64_C(1007), timecounter_read(&tc));
	KUNIT_EXPECT_EQ(test, U64_C(110), tc.cycle_last);
	KUNIT_EXPECT_EQ(test, U64_C(1007), tc.nsec);
	KUNIT_EXPECT_EQ(test, U64_C(2), tc.frac);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&counter.read_calls));

	atomic64_set(&counter.cycles, 120);
	KUNIT_EXPECT_EQ(test, U64_C(1015), timecounter_read(&tc));
	KUNIT_EXPECT_EQ(test, U64_C(120), tc.cycle_last);
	KUNIT_EXPECT_EQ(test, U64_C(1015), tc.nsec);
	KUNIT_EXPECT_EQ(test, U64_C(0), tc.frac);

	KUNIT_EXPECT_EQ(test, U64_C(1015), timecounter_read(&tc));
	KUNIT_EXPECT_EQ(test, U64_C(0), tc.frac);
	KUNIT_EXPECT_EQ(test, 4, atomic_read(&counter.read_calls));
}

static void timecounter_state_test_wrap_and_scale(struct kunit *test)
{
	struct timecounter_test_counter counter;
	struct timecounter tc;

	timecounter_test_counter_init(&counter, 0x3f, 5, 3, 63);
	timecounter_init(&tc, &counter.cc, 0);

	atomic64_set(&counter.cycles, 2);
	KUNIT_EXPECT_EQ(test, U64_C(1), timecounter_read(&tc));
	KUNIT_EXPECT_EQ(test, U64_C(2), tc.cycle_last);
	KUNIT_EXPECT_EQ(test, U64_C(7), tc.mask);
	KUNIT_EXPECT_EQ(test, U64_C(7), tc.frac);

	atomic64_set(&counter.cycles, 0);
	KUNIT_EXPECT_EQ(test, U64_C(40), timecounter_read(&tc));
	KUNIT_EXPECT_EQ(test, U64_C(0), tc.cycle_last);
	KUNIT_EXPECT_EQ(test, U64_C(5), tc.frac);

	timecounter_test_counter_init(&counter, U64_MAX, 1, 0, U64_MAX - 1);
	timecounter_init(&tc, &counter.cc, 0);
	atomic64_set(&counter.cycles, 2);
	KUNIT_EXPECT_EQ(test, U64_C(4), timecounter_read(&tc));
	KUNIT_EXPECT_EQ(test, U64_C(2), tc.cycle_last);

	timecounter_test_counter_init(&counter, U64_MAX, 1, 63, 0);
	timecounter_init(&tc, &counter.cc, 0);
	atomic64_set(&counter.cycles, U64_MAX);
	KUNIT_EXPECT_EQ(test, U64_C(1), timecounter_read(&tc));
	KUNIT_EXPECT_EQ(test, U64_C(0x7fffffffffffffff), tc.frac);
	KUNIT_EXPECT_EQ(test, U64_C(1), timecounter_read(&tc));
}

static void timecounter_state_test_inline_parity(struct kunit *test)
{
	struct timecounter_test_counter counter;
	struct timecounter tc;

	timecounter_test_counter_init(&counter, 0x3ff, 7, 3, 500);
	timecounter_init(&tc, &counter.cc, 10000);

	atomic64_set(&counter.cycles, 520);
	KUNIT_EXPECT_EQ(test, U64_C(10017), timecounter_read(&tc));
	KUNIT_EXPECT_EQ(test, U64_C(10017), timecounter_cyc2time(&tc, 520));
	KUNIT_EXPECT_EQ(test, U64_C(10026), timecounter_cyc2time(&tc, 530));
	KUNIT_EXPECT_EQ(test, U64_C(10000), timecounter_cyc2time(&tc, 500));

	timecounter_adjtime(&tc, -17);
	atomic64_set(&counter.cycles, 530);
	KUNIT_EXPECT_EQ(test, U64_C(10009), timecounter_read(&tc));
	KUNIT_EXPECT_EQ(test, U64_C(10009), timecounter_cyc2time(&tc, 530));
}

static void timecounter_state_test_read_delta_entry(struct kunit *test)
{
	struct timecounter_test_counter counter;
	struct timecounter tc;

	timecounter_test_counter_init(&counter, 0xff, 3, 2, 10);
	timecounter_init(&tc, &counter.cc, 500);

	atomic64_set(&counter.cycles, 12);
	KUNIT_EXPECT_EQ(test, U64_C(1), timecounter_state_test_read_delta(&tc));
	KUNIT_EXPECT_EQ(test, U64_C(12), tc.cycle_last);
	KUNIT_EXPECT_EQ(test, U64_C(2), tc.frac);
	KUNIT_EXPECT_EQ(test, U64_C(500), tc.nsec);

	atomic64_set(&counter.cycles, 13);
	KUNIT_EXPECT_EQ(test, U64_C(501), timecounter_read(&tc));
	KUNIT_EXPECT_EQ(test, U64_C(13), tc.cycle_last);
	KUNIT_EXPECT_EQ(test, U64_C(1), tc.frac);
	KUNIT_EXPECT_EQ(test, 3, atomic_read(&counter.read_calls));
}

static void timecounter_state_test_failure_recovery(struct kunit *test)
{
	struct timecounter_test_counter old_counter;
	struct timecounter_test_counter counter;
	struct timecounter tc;

	timecounter_test_counter_init(&old_counter, 0x7f, 1, 0, 11);
	timecounter_test_counter_init(&counter, 0xff, 2, 2, 123);
	tc.cc = &old_counter.cc;
	tc.cycle_last = 11;
	tc.nsec = 22;
	tc.mask = 33;
	tc.frac = 44;

#ifdef CONFIG_RUST_TIMECOUNTER_STATE
	rust_timecounter_state_test_reset();
	rust_timecounter_state_test_fail_next(
		TIMECOUNTER_STATE_TEST_FAILURE_INIT_AFTER_CALLBACK);
	timecounter_init(&tc, &counter.cc, 1000);

	KUNIT_EXPECT_PTR_EQ(test, &old_counter.cc, tc.cc);
	KUNIT_EXPECT_EQ(test, U64_C(11), tc.cycle_last);
	KUNIT_EXPECT_EQ(test, U64_C(22), tc.nsec);
	KUNIT_EXPECT_EQ(test, U64_C(33), tc.mask);
	KUNIT_EXPECT_EQ(test, U64_C(44), tc.frac);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&counter.read_calls));
	KUNIT_EXPECT_EQ(test, 1, rust_timecounter_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_timecounter_state_test_count(
				TIMECOUNTER_STATE_TEST_ENTRY_INIT,
				TIMECOUNTER_STATE_TEST_STAGE_FAILURE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_timecounter_state_test_count(
				TIMECOUNTER_STATE_TEST_ENTRY_INIT,
				TIMECOUNTER_STATE_TEST_STAGE_ROLLBACK));
	KUNIT_EXPECT_EQ(test, 0,
			rust_timecounter_state_test_count(
				TIMECOUNTER_STATE_TEST_ENTRY_INIT,
				TIMECOUNTER_STATE_TEST_STAGE_PROGRESS));

	rust_timecounter_state_test_reset();
	timecounter_init(&tc, &counter.cc, 1000);
	KUNIT_EXPECT_EQ(test, 0, rust_timecounter_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, U64_C(123), tc.cycle_last);
	KUNIT_EXPECT_EQ(test, U64_C(3), tc.mask);
	KUNIT_EXPECT_EQ(test, 0, tc.frac);

	atomic64_set(&counter.cycles, 130);
	rust_timecounter_state_test_reset();
	rust_timecounter_state_test_fail_next(
		TIMECOUNTER_STATE_TEST_FAILURE_READ_DELTA);
	KUNIT_EXPECT_EQ(test, U64_C(0), timecounter_state_test_read_delta(&tc));
	KUNIT_EXPECT_EQ(test, U64_C(123), tc.cycle_last);
	KUNIT_EXPECT_EQ(test, U64_C(1000), tc.nsec);
	KUNIT_EXPECT_EQ(test, U64_C(0), tc.frac);
	KUNIT_EXPECT_EQ(test, 1, rust_timecounter_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_timecounter_state_test_count(
				TIMECOUNTER_STATE_TEST_ENTRY_READ_DELTA,
				TIMECOUNTER_STATE_TEST_STAGE_FAILURE));

	rust_timecounter_state_test_reset();
	rust_timecounter_state_test_fail_next(
		TIMECOUNTER_STATE_TEST_FAILURE_READ);
	KUNIT_EXPECT_EQ(test, U64_C(1000), timecounter_read(&tc));
	KUNIT_EXPECT_EQ(test, U64_C(123), tc.cycle_last);
	KUNIT_EXPECT_EQ(test, U64_C(1000), tc.nsec);
	KUNIT_EXPECT_EQ(test, U64_C(0), tc.frac);
	KUNIT_EXPECT_EQ(test, 1, rust_timecounter_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_timecounter_state_test_count(
				TIMECOUNTER_STATE_TEST_ENTRY_READ,
				TIMECOUNTER_STATE_TEST_STAGE_FAILURE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_timecounter_state_test_count(
				TIMECOUNTER_STATE_TEST_ENTRY_READ_DELTA,
				TIMECOUNTER_STATE_TEST_STAGE_PROGRESS));

	rust_timecounter_state_test_reset();
	atomic64_set(&counter.cycles, 141);
	KUNIT_EXPECT_EQ(test, U64_C(1009), timecounter_read(&tc));
	KUNIT_EXPECT_EQ(test, U64_C(141), tc.cycle_last);
	KUNIT_EXPECT_EQ(test, 0, rust_timecounter_state_test_failure_count());
#else
	timecounter_init(&tc, &counter.cc, 1000);
	KUNIT_EXPECT_EQ(test, U64_C(123), tc.cycle_last);
	atomic64_set(&counter.cycles, 130);
	KUNIT_EXPECT_EQ(test, U64_C(1003), timecounter_read(&tc));
	KUNIT_EXPECT_EQ(test, U64_C(130), tc.cycle_last);
	timecounter_init(&tc, &counter.cc, 2000);
	KUNIT_EXPECT_EQ(test, U64_C(130), tc.cycle_last);
	KUNIT_EXPECT_EQ(test, U64_C(2000), tc.nsec);
	KUNIT_EXPECT_EQ(test, U64_C(0), tc.frac);
#endif
}

static struct timecounter_test_counter *
timecounter_test_worker_counter(struct timecounter_test_workers *workers)
{
	return &workers->counter;
}

static int timecounter_test_worker(void *data)
{
	struct timecounter_test_worker *worker = data;
	struct timecounter_test_workers *workers = worker->workers;
	struct timecounter_test_counter *counter =
		timecounter_test_worker_counter(workers);
	unsigned long flags;
	unsigned int round;
	u64 last = 0;

	complete(&worker->started);
	wait_for_completion(&workers->gate);

	local_irq_save(flags);
	if (smp_processor_id() != worker->expected_cpu) {
		atomic_set(&worker->result, -EINVAL);
		goto out;
	}

	for (round = 0; round < TIMECOUNTER_TEST_ROUNDS; round++) {
		u64 now;

		raw_spin_lock(&workers->lock);
		atomic64_inc(&counter->cycles);
		now = timecounter_read(&workers->tc);
		raw_spin_unlock(&workers->lock);

		if (now <= last) {
			atomic_set(&worker->result, -EINVAL);
			break;
		}
		last = now;
		atomic_inc(&worker->loops);
	}
out:
	local_irq_restore(flags);
	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();

	return atomic_read(&worker->result);
}

static void timecounter_test_stop_workers(void *data)
{
	struct timecounter_test_workers *workers = data;
	unsigned int index;

	complete_all(&workers->gate);
	for (index = 0; index < TIMECOUNTER_TEST_WORKERS; index++) {
		if (!workers->task_refs[index])
			continue;
		kthread_stop(workers->tasks[index]);
		put_task_struct(workers->tasks[index]);
		workers->tasks[index] = NULL;
		workers->task_refs[index] = false;
	}
}

static void timecounter_state_test_concurrent_four_workers(struct kunit *test)
{
	struct timecounter_test_workers *workers;
	struct task_struct *task;
	unsigned int index;
	int ret;

	if (num_online_cpus() < TIMECOUNTER_TEST_WORKERS)
		kunit_skip(
			test,
			"four-worker timecounter ordering requires four CPUs");

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	raw_spin_lock_init(&workers->lock);
	init_completion(&workers->gate);
	timecounter_test_counter_init(&workers->counter, U64_MAX, 1, 0, 0);
	timecounter_init(&workers->tc, &workers->counter.cc, 1000);

	ret = kunit_add_action_or_reset(test, timecounter_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	for (index = 0; index < TIMECOUNTER_TEST_WORKERS; index++) {
		struct timecounter_test_worker *worker =
			&workers->workers[index];

		init_completion(&worker->started);
		init_completion(&worker->done);
		worker->workers = workers;
		worker->expected_cpu = index % num_online_cpus();
		atomic_set(&worker->result, 0);
		atomic_set(&worker->loops, 0);
		task = kthread_create_on_cpu(
			timecounter_test_worker, worker, worker->expected_cpu,
			timecounter_test_worker_names[index]);
		KUNIT_ASSERT_FALSE(test, IS_ERR(task));
		get_task_struct(task);
		workers->tasks[index] = task;
		workers->task_refs[index] = true;
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(task));
	}

	for (index = 0; index < TIMECOUNTER_TEST_WORKERS; index++)
		KUNIT_ASSERT_GT(test,
				wait_for_completion_timeout(
					&workers->workers[index].started,
					TIMECOUNTER_TEST_TIMEOUT),
				0);
	complete_all(&workers->gate);

	for (index = 0; index < TIMECOUNTER_TEST_WORKERS; index++) {
		struct timecounter_test_worker *worker =
			&workers->workers[index];

		if (!wait_for_completion_timeout(&worker->done,
						 TIMECOUNTER_TEST_TIMEOUT)) {
			KUNIT_FAIL(
				test,
				"timecounter worker %u timed out after %d loops with result %d\n",
				index, atomic_read(&worker->loops),
				atomic_read(&worker->result));
			return;
		}
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&worker->result));
		KUNIT_EXPECT_EQ(test, TIMECOUNTER_TEST_ROUNDS,
				atomic_read(&worker->loops));
	}

	for (index = 0; index < TIMECOUNTER_TEST_WORKERS; index++) {
		task = workers->tasks[index];
		ret = kthread_stop(task);
		KUNIT_EXPECT_EQ(test, 0, ret);
		put_task_struct(task);
		workers->tasks[index] = NULL;
		workers->task_refs[index] = false;
	}
	kunit_remove_action(test, timecounter_test_stop_workers, workers);

	KUNIT_EXPECT_EQ(test,
			U64_C(1000) + TIMECOUNTER_TEST_WORKERS *
					      TIMECOUNTER_TEST_ROUNDS,
			workers->tc.nsec);
	KUNIT_EXPECT_EQ(
		test, (u64)(TIMECOUNTER_TEST_WORKERS * TIMECOUNTER_TEST_ROUNDS),
		workers->tc.cycle_last);
	KUNIT_EXPECT_EQ(test,
			1 + (unsigned int)(TIMECOUNTER_TEST_WORKERS *
					   TIMECOUNTER_TEST_ROUNDS),
			atomic_read(&workers->counter.read_calls));
	KUNIT_EXPECT_EQ(test, 0, workers->tc.frac);
}

static struct kunit_case timecounter_state_test_cases[] = {
	KUNIT_CASE(timecounter_state_test_init_read),
	KUNIT_CASE(timecounter_state_test_wrap_and_scale),
	KUNIT_CASE(timecounter_state_test_inline_parity),
	KUNIT_CASE(timecounter_state_test_read_delta_entry),
	KUNIT_CASE(timecounter_state_test_failure_recovery),
	KUNIT_CASE(timecounter_state_test_concurrent_four_workers),
	{},
};

static struct kunit_suite timecounter_state_test_suite = {
	.name = "timecounter_state",
	.test_cases = timecounter_state_test_cases,
};

kunit_test_suite(timecounter_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for timecounter state");
MODULE_LICENSE("GPL");
