// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/posix-cpu-timer-state-rust.h>
#include <linux/posix-timers.h>
#include <linux/sched.h>
#include <linux/time.h>
#include <linux/types.h>

#define POSIX_CPU_TEST_LONG_SEC 3600
#define POSIX_CPU_TEST_WORKERS 4
#define POSIX_CPU_TEST_ROUNDS 32
#define POSIX_CPU_TEST_TIMER_DISARMED 0
#define POSIX_CPU_TEST_TIMER_RETRY 1

struct posix_cpu_test_worker {
	struct completion started;
	struct completion done;
	struct completion *go;
	int ret;
};

struct posix_cpu_test_workers {
	struct completion go;
	struct posix_cpu_test_worker worker[POSIX_CPU_TEST_WORKERS];
	struct task_struct *task[POSIX_CPU_TEST_WORKERS];
};

static struct k_itimer *posix_cpu_test_timer_alloc(struct kunit *test,
						   clockid_t clock, int notify)
{
	struct k_itimer *timer;

	timer = kunit_kzalloc(test, sizeof(*timer), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, timer);
	spin_lock_init(&timer->it_lock);
	timer->it_clock = clock;
	timer->it_sigev_notify = notify;

	KUNIT_ASSERT_EQ(test, 0, posix_cpu_timer_test_timer_create(timer));
	return timer;
}

static void posix_cpu_test_timer_set(struct kunit *test, struct k_itimer *timer,
				     long sec, struct itimerspec64 *old)
{
	struct itimerspec64 value = {
		.it_value.tv_sec = sec,
	};

	spin_lock_irq(&timer->it_lock);
	KUNIT_ASSERT_EQ(test, 0,
			posix_cpu_timer_test_timer_set(timer, 0, &value, old));
	spin_unlock_irq(&timer->it_lock);
}

static void posix_cpu_test_timer_del(struct kunit *test, struct k_itimer *timer)
{
	int ret;

	spin_lock_irq(&timer->it_lock);
	ret = posix_cpu_timer_test_timer_del(timer);
	spin_unlock_irq(&timer->it_lock);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, POSIX_CPU_TEST_TIMER_DISARMED, timer->it_status);
}

static void posix_cpu_test_clock_queries(struct kunit *test)
{
	const clockid_t invalid = make_process_cpuclock(0, CPUCLOCK_MAX);
	const clockid_t process = make_process_cpuclock(0, CPUCLOCK_SCHED);
	const clockid_t thread = make_thread_cpuclock(0, CPUCLOCK_SCHED);
	struct timespec64 value = {};

	KUNIT_EXPECT_EQ(test, 0,
			posix_cpu_timer_test_clock_getres(process, &value));
	KUNIT_EXPECT_EQ(test, 0, value.tv_sec);
	KUNIT_EXPECT_EQ(test, 1, value.tv_nsec);
	value = (struct timespec64){};
	KUNIT_EXPECT_EQ(test, 0,
			posix_cpu_timer_test_clock_getres(thread, &value));
	KUNIT_EXPECT_EQ(test, 0, value.tv_sec);
	KUNIT_EXPECT_EQ(test, 1, value.tv_nsec);

	KUNIT_EXPECT_EQ(test, -EPERM,
			posix_cpu_timer_test_clock_set(process, &value));
	KUNIT_EXPECT_EQ(test, 0,
			posix_cpu_timer_test_clock_get(process, &value));
	KUNIT_EXPECT_GE(test, value.tv_sec, 0);
	KUNIT_EXPECT_GE(test, value.tv_nsec, 0);

	value = (struct timespec64){};
	KUNIT_EXPECT_EQ(test, 0,
			posix_cpu_timer_test_clock_get(thread, &value));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			posix_cpu_timer_test_clock_getres(invalid, &value));
}

static void posix_cpu_test_clock_resolution(struct kunit *test)
{
	struct timespec64 value = {};
	clockid_t clock = make_process_cpuclock(0, CPUCLOCK_PROF);

	KUNIT_EXPECT_EQ(test, 0,
			posix_cpu_timer_test_clock_getres(clock, &value));
	KUNIT_EXPECT_EQ(test, 0, value.tv_sec);
	KUNIT_EXPECT_EQ(test, DIV_ROUND_UP(NSEC_PER_SEC, HZ), value.tv_nsec);
}

static void posix_cpu_test_timer_lifecycle(struct kunit *test)
{
	const clockid_t clock = make_process_cpuclock(0, CPUCLOCK_SCHED);
	struct itimerspec64 old = {};
	struct itimerspec64 value = {};
	struct k_itimer *timer;

	timer = posix_cpu_test_timer_alloc(test, clock, SIGEV_SIGNAL);
	posix_cpu_test_timer_set(test, timer, POSIX_CPU_TEST_LONG_SEC, &old);
	KUNIT_EXPECT_EQ(test, 0, old.it_value.tv_sec);

	spin_lock_irq(&timer->it_lock);
	posix_cpu_timer_test_timer_get(timer, &value);
	spin_unlock_irq(&timer->it_lock);
	KUNIT_EXPECT_GT(test, value.it_value.tv_sec, 0);
	KUNIT_EXPECT_LE(test, value.it_value.tv_sec, POSIX_CPU_TEST_LONG_SEC);
	KUNIT_EXPECT_NOT_NULL(test, timer->it.cpu.head);

	posix_cpu_test_timer_set(test, timer, 0, &old);
	KUNIT_EXPECT_GT(test, old.it_value.tv_sec, 0);
	KUNIT_EXPECT_NULL(test, timer->it.cpu.head);
	posix_cpu_test_timer_del(test, timer);
}

static void posix_cpu_test_timer_none_lifecycle(struct kunit *test)
{
	const clockid_t clock = make_process_cpuclock(0, CPUCLOCK_VIRT);
	struct itimerspec64 value = {};
	struct k_itimer *timer;

	timer = posix_cpu_test_timer_alloc(test, clock, SIGEV_NONE);
	posix_cpu_test_timer_set(test, timer, POSIX_CPU_TEST_LONG_SEC, NULL);
	KUNIT_EXPECT_NULL(test, timer->it.cpu.head);

	spin_lock_irq(&timer->it_lock);
	posix_cpu_timer_test_timer_get(timer, &value);
	spin_unlock_irq(&timer->it_lock);
	KUNIT_EXPECT_GT(test, value.it_value.tv_sec, 0);
	KUNIT_EXPECT_LE(test, value.it_value.tv_sec, POSIX_CPU_TEST_LONG_SEC);

	posix_cpu_test_timer_set(test, timer, 0, NULL);
	spin_lock_irq(&timer->it_lock);
	memset(&value, 0, sizeof(value));
	posix_cpu_timer_test_timer_get(timer, &value);
	spin_unlock_irq(&timer->it_lock);
	KUNIT_EXPECT_EQ(test, 0, value.it_value.tv_sec);
	KUNIT_EXPECT_EQ(test, 0, value.it_value.tv_nsec);
	posix_cpu_test_timer_del(test, timer);
}

static void posix_cpu_test_timer_rearm(struct kunit *test)
{
	const clockid_t clock = make_process_cpuclock(0, CPUCLOCK_SCHED);
	struct k_itimer *timer;

	timer = posix_cpu_test_timer_alloc(test, clock, SIGEV_SIGNAL);
	posix_cpu_test_timer_set(test, timer, POSIX_CPU_TEST_LONG_SEC, NULL);

	spin_lock_irq(&timer->it_lock);
	KUNIT_EXPECT_TRUE(test, cpu_timer_dequeue(&timer->it.cpu));
	timer->it_interval = NSEC_PER_SEC;
	timer->it.cpu.node.expires = 1;
	KUNIT_EXPECT_TRUE(test, posix_cpu_timer_test_timer_rearm(timer));
	KUNIT_EXPECT_NOT_NULL(test, timer->it.cpu.head);
	KUNIT_EXPECT_GT(test, timer->it.cpu.node.expires, 1);
	spin_unlock_irq(&timer->it_lock);

	posix_cpu_test_timer_del(test, timer);
}

static int posix_cpu_test_worker(void *data)
{
	struct posix_cpu_test_worker *worker = data;
	const clockid_t clock = make_process_cpuclock(0, CPUCLOCK_SCHED);
	struct itimerspec64 value = {
		.it_value.tv_sec = POSIX_CPU_TEST_LONG_SEC,
	};
	struct k_itimer timer;
	int round;

	complete(&worker->started);
	wait_for_completion(worker->go);

	for (round = 0; round < POSIX_CPU_TEST_ROUNDS; round++) {
		memset(&timer, 0, sizeof(timer));
		spin_lock_init(&timer.it_lock);
		timer.it_clock = clock;
		timer.it_sigev_notify = SIGEV_SIGNAL;

		if (posix_cpu_timer_test_timer_create(&timer)) {
			worker->ret = -EIO;
			break;
		}
		spin_lock_irq(&timer.it_lock);
		worker->ret =
			posix_cpu_timer_test_timer_set(&timer, 0, &value, NULL);
		if (!worker->ret)
			worker->ret = posix_cpu_timer_test_timer_del(&timer);
		spin_unlock_irq(&timer.it_lock);
		if (worker->ret)
			break;
		if (!(round & 7))
			cond_resched();
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return worker->ret;
}

static void posix_cpu_test_stop_workers(void *data)
{
	struct posix_cpu_test_workers *workers = data;
	int i;

	complete_all(&workers->go);
	for (i = 0; i < POSIX_CPU_TEST_WORKERS; i++) {
		if (workers->task[i]) {
			kthread_stop(workers->task[i]);
			workers->task[i] = NULL;
		}
	}
}

static void posix_cpu_test_concurrent_workers(struct kunit *test)
{
	struct posix_cpu_test_workers *workers;
	int ret;
	int i;

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	init_completion(&workers->go);
	ret = kunit_add_action_or_reset(test, posix_cpu_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	for (i = 0; i < POSIX_CPU_TEST_WORKERS; i++) {
		init_completion(&workers->worker[i].started);
		init_completion(&workers->worker[i].done);
		workers->worker[i].go = &workers->go;
		workers->task[i] = kthread_create(posix_cpu_test_worker,
						  &workers->worker[i],
						  "posix-cpu-test-%d", i);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, workers->task[i]);
		wake_up_process(workers->task[i]);
	}

	for (i = 0; i < POSIX_CPU_TEST_WORKERS; i++)
		wait_for_completion(&workers->worker[i].started);
	complete_all(&workers->go);

	for (i = 0; i < POSIX_CPU_TEST_WORKERS; i++) {
		wait_for_completion(&workers->worker[i].done);
		ret = kthread_stop(workers->task[i]);
		workers->task[i] = NULL;
		KUNIT_EXPECT_EQ(test, 0, ret);
	}
	kunit_remove_action(test, posix_cpu_test_stop_workers, workers);
}

static void posix_cpu_test_group_init(struct kunit *test)
{
	struct posix_cputimers timers;

	posix_cputimers_group_init(&timers, 3);
	KUNIT_EXPECT_EQ(test, 3 * NSEC_PER_SEC,
			timers.bases[CPUCLOCK_PROF].nextevt);
	KUNIT_EXPECT_TRUE(test, timers.timers_active);

	posix_cputimers_group_init(&timers, RLIM_INFINITY);
	KUNIT_EXPECT_EQ(test, U64_MAX, timers.bases[CPUCLOCK_PROF].nextevt);
	KUNIT_EXPECT_FALSE(test, timers.timers_active);
}

#ifdef CONFIG_RUST_POSIX_CPU_TIMER_STATE
static void posix_cpu_test_native_bump(struct kunit *test)
{
	struct rust_posix_cpu_timer_value value;

	value = rust_posix_cpu_timer_state_test_bump(NSEC_PER_SEC, NSEC_PER_SEC,
						     500 * NSEC_PER_MSEC);
	KUNIT_EXPECT_EQ(test, NSEC_PER_SEC, value.remaining);
	KUNIT_EXPECT_EQ(test, -1, value.overrun);

	value = rust_posix_cpu_timer_state_test_bump(NSEC_PER_SEC, NSEC_PER_SEC,
						     4 * NSEC_PER_SEC);
	KUNIT_EXPECT_EQ(test, 4 * NSEC_PER_SEC, value.remaining);
	KUNIT_EXPECT_EQ(test, 2, value.overrun);
}

static void posix_cpu_test_native_failures(struct kunit *test)
{
	const clockid_t clock = make_process_cpuclock(0, CPUCLOCK_SCHED);
	struct itimerspec64 value = {
		.it_value.tv_sec = 1,
	};
	struct k_itimer timer = {};

	rust_posix_cpu_timer_state_test_reset();
	spin_lock_init(&timer.it_lock);
	timer.it_clock = clock;
	timer.it_sigev_notify = SIGEV_NONE;

	rust_posix_cpu_timer_state_test_fail_next(RUST_POSIX_CPU_STAGE_CREATE);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			posix_cpu_timer_test_timer_create(&timer));
	rust_posix_cpu_timer_state_test_fail_next(RUST_POSIX_CPU_STAGE_SET);
	spin_lock_irq(&timer.it_lock);
	KUNIT_EXPECT_EQ(test, POSIX_CPU_TEST_TIMER_RETRY,
			posix_cpu_timer_test_timer_set(&timer, 0, &value,
						       NULL));
	rust_posix_cpu_timer_state_test_fail_next(RUST_POSIX_CPU_STAGE_DEL);
	KUNIT_EXPECT_EQ(test, POSIX_CPU_TEST_TIMER_RETRY,
			posix_cpu_timer_test_timer_del(&timer));
	spin_unlock_irq(&timer.it_lock);
	rust_posix_cpu_timer_state_test_fail_next(RUST_POSIX_CPU_STAGE_PROCESS);
	KUNIT_EXPECT_EQ(test, -ESRCH, update_rlimit_cpu(current, 1));
	KUNIT_EXPECT_EQ(test, 4,
			rust_posix_cpu_timer_state_test_failure_count());
}

static void posix_cpu_test_native_stages(struct kunit *test)
{
	u32 stage;

	rust_posix_cpu_timer_state_test_reset();
	rust_posix_cpu_timer_state_test_observe_all();
	for (stage = 0; stage < RUST_POSIX_CPU_STAGE_COUNT; stage++) {
		u32 count = rust_posix_cpu_timer_state_test_count(stage);

		KUNIT_EXPECT_GE(test, count, 1);
	}
}
#endif

static struct kunit_case posix_cpu_test_cases[] = {
	KUNIT_CASE(posix_cpu_test_clock_queries),
	KUNIT_CASE(posix_cpu_test_clock_resolution),
	KUNIT_CASE(posix_cpu_test_timer_lifecycle),
	KUNIT_CASE(posix_cpu_test_timer_none_lifecycle),
	KUNIT_CASE(posix_cpu_test_timer_rearm),
	KUNIT_CASE(posix_cpu_test_concurrent_workers),
	KUNIT_CASE(posix_cpu_test_group_init),
#ifdef CONFIG_RUST_POSIX_CPU_TIMER_STATE
	KUNIT_CASE(posix_cpu_test_native_bump),
	KUNIT_CASE(posix_cpu_test_native_failures),
	KUNIT_CASE(posix_cpu_test_native_stages),
#endif
	{}
};

static struct kunit_suite posix_cpu_test_suite = {
	.name = "posix_cpu_timer_state",
	.test_cases = posix_cpu_test_cases,
};

kunit_test_suite(posix_cpu_test_suite);

MODULE_DESCRIPTION("KUnit tests for POSIX CPU timer state");
MODULE_LICENSE("GPL");
