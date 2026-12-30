// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/irqflags.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/tick-device-state-rust.h>

#include "../../kernel/time/tick-sched.h"
#include "../../kernel/time/tick-internal.h"

#define TICK_DEVICE_TEST_WORKERS 4
#define TICK_DEVICE_TEST_ROUNDS 64

struct tick_device_test_device {
	struct clock_event_device dev;
	atomic_t periodic_calls;
	atomic_t oneshot_calls;
	atomic_t stopped_calls;
	atomic_t shutdown_calls;
	atomic_t next_calls;
	atomic_t next_ktime_calls;
	atomic_t resume_calls;
	atomic_t callback_result;
};

struct tick_device_test_harness {
	struct tick_device td;
	struct tick_device_test_device current_dev;
	struct tick_device_test_device candidate;
	struct tick_device_state_test_context ctx;
	unsigned long saved_irq_flags;
	bool irq_guard_active;
};

static struct tick_device_test_device *
tick_device_test_from_dev(struct clock_event_device *dev)
{
	return container_of(dev, struct tick_device_test_device, dev);
}

static int tick_device_test_set_periodic(struct clock_event_device *dev)
{
	struct tick_device_test_device *test_dev =
		tick_device_test_from_dev(dev);

	atomic_inc(&test_dev->periodic_calls);
	return atomic_read(&test_dev->callback_result);
}

static int tick_device_test_set_oneshot(struct clock_event_device *dev)
{
	struct tick_device_test_device *test_dev =
		tick_device_test_from_dev(dev);

	atomic_inc(&test_dev->oneshot_calls);
	return atomic_read(&test_dev->callback_result);
}

static int tick_device_test_set_stopped(struct clock_event_device *dev)
{
	struct tick_device_test_device *test_dev =
		tick_device_test_from_dev(dev);

	atomic_inc(&test_dev->stopped_calls);
	return atomic_read(&test_dev->callback_result);
}

static int tick_device_test_set_shutdown(struct clock_event_device *dev)
{
	struct tick_device_test_device *test_dev =
		tick_device_test_from_dev(dev);

	atomic_inc(&test_dev->shutdown_calls);
	return atomic_read(&test_dev->callback_result);
}

static int tick_device_test_set_next_event(unsigned long cycles,
					   struct clock_event_device *dev)
{
	struct tick_device_test_device *test_dev =
		tick_device_test_from_dev(dev);

	atomic_inc(&test_dev->next_calls);
	return atomic_read(&test_dev->callback_result);
}

static int tick_device_test_set_next_ktime(ktime_t expires,
					   struct clock_event_device *dev)
{
	struct tick_device_test_device *test_dev =
		tick_device_test_from_dev(dev);

	atomic_inc(&test_dev->next_ktime_calls);
	return atomic_read(&test_dev->callback_result);
}

static int tick_device_test_resume(struct clock_event_device *dev)
{
	struct tick_device_test_device *test_dev =
		tick_device_test_from_dev(dev);

	atomic_inc(&test_dev->resume_calls);
	return atomic_read(&test_dev->callback_result);
}

static void tick_device_test_event_handler(struct clock_event_device *dev)
{
}

static void
tick_device_test_device_init(struct tick_device_test_device *test_dev,
			     unsigned int cpu, int rating)
{
	memset(test_dev, 0, sizeof(*test_dev));
	test_dev->dev.name = "tick-device-state-test";
	test_dev->dev.features = CLOCK_EVT_FEAT_PERIODIC |
				 CLOCK_EVT_FEAT_ONESHOT;
	test_dev->dev.set_next_event = tick_device_test_set_next_event;
	test_dev->dev.set_next_ktime = tick_device_test_set_next_ktime;
	test_dev->dev.set_state_periodic = tick_device_test_set_periodic;
	test_dev->dev.set_state_oneshot = tick_device_test_set_oneshot;
	test_dev->dev.set_state_oneshot_stopped = tick_device_test_set_stopped;
	test_dev->dev.set_state_shutdown = tick_device_test_set_shutdown;
	test_dev->dev.tick_resume = tick_device_test_resume;
	test_dev->dev.state_use_accessors = CLOCK_EVT_STATE_DETACHED;
	test_dev->dev.mult = 1;
	test_dev->dev.shift = 0;
	test_dev->dev.min_delta_ticks = 1;
	test_dev->dev.max_delta_ticks = 1000000;
	test_dev->dev.min_delta_ns = 1;
	test_dev->dev.max_delta_ns = 1000000;
	test_dev->dev.rating = rating;
	test_dev->dev.irq = -1;
	test_dev->dev.cpumask = cpumask_of(cpu);
	INIT_LIST_HEAD(&test_dev->dev.list);
	atomic_set(&test_dev->periodic_calls, 0);
	atomic_set(&test_dev->oneshot_calls, 0);
	atomic_set(&test_dev->stopped_calls, 0);
	atomic_set(&test_dev->shutdown_calls, 0);
	atomic_set(&test_dev->next_calls, 0);
	atomic_set(&test_dev->next_ktime_calls, 0);
	atomic_set(&test_dev->resume_calls, 0);
	atomic_set(&test_dev->callback_result, 0);
}

#ifdef CONFIG_RUST_TICK_DEVICE_STATE
static void
tick_device_test_finish_harness(struct tick_device_test_harness *harness)
{
	if (!harness->irq_guard_active)
		return;

	tick_device_state_test_clear_context();
	rust_tick_device_state_test_reset();
	local_irq_restore(harness->saved_irq_flags);
	harness->irq_guard_active = false;
}

static void tick_device_test_clear_context(void *data)
{
	tick_device_test_finish_harness(data);
}

static struct tick_device_test_harness *
tick_device_test_prepare_harness(struct kunit *test)
{
	struct tick_device_test_harness *harness;
	unsigned int cpu = smp_processor_id();
	int ret;

	harness = kunit_kzalloc(test, sizeof(*harness), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, harness);
	tick_device_test_device_init(&harness->current_dev, cpu, 100);
	tick_device_test_device_init(&harness->candidate, cpu, 200);
	harness->td.evtdev = &harness->current_dev.dev;
	harness->td.mode = TICKDEV_MODE_PERIODIC;

	harness->ctx.td = &harness->td;
	harness->ctx.cpu = cpu;
	harness->ctx.do_timer_cpu = -2;
	harness->ctx.boot_cpu = -1;
	harness->ctx.first_online_cpu = cpu;
	harness->ctx.online_cpus = 1;
	harness->ctx.now = 1000;
	harness->ctx.next_period = 1000;
	harness->ctx.nohz_full = false;
	harness->ctx.timekeeping_valid = true;
	harness->ctx.user_mode = false;
	harness->ctx.module_get_result = true;
	harness->ctx.irq_affinity_allowed = true;
	harness->ctx.broadcast_uses = false;
	harness->ctx.broadcast_resume_check = true;

	ret = kunit_add_action_or_reset(test, tick_device_test_clear_context,
					harness);
	KUNIT_ASSERT_EQ(test, 0, ret);
	local_irq_save(harness->saved_irq_flags);
	harness->irq_guard_active = true;
	tick_device_state_test_set_context(&harness->ctx);
	rust_tick_device_state_test_reset();
	return harness;
}
#endif

static void tick_device_state_test_selection(struct kunit *test)
{
	struct tick_device_test_device current_dev;
	struct tick_device_test_device candidate;
	struct cpumask empty_mask;
	unsigned int cpu = smp_processor_id();

	tick_device_test_device_init(&current_dev, cpu, 100);
	tick_device_test_device_init(&candidate, cpu, 200);
	cpumask_clear(&empty_mask);

	KUNIT_EXPECT_TRUE(test, tick_check_replacement(NULL, &candidate.dev));
	KUNIT_EXPECT_TRUE(test, tick_check_replacement(&current_dev.dev,
						       &candidate.dev));

	candidate.dev.rating = 50;
	KUNIT_EXPECT_FALSE(test, tick_check_replacement(&current_dev.dev,
							&candidate.dev));

	candidate.dev.rating = 200;
	candidate.dev.cpumask = &empty_mask;
	KUNIT_EXPECT_FALSE(test, tick_check_replacement(NULL, &candidate.dev));

	candidate.dev.cpumask = cpumask_of(cpu);
	candidate.dev.features = CLOCK_EVT_FEAT_PERIODIC;
	current_dev.dev.features = CLOCK_EVT_FEAT_ONESHOT;
	KUNIT_EXPECT_FALSE(test, tick_check_replacement(&current_dev.dev,
							&candidate.dev));
}

static void tick_device_state_test_setup_oneshot(struct kunit *test)
{
	struct tick_device_test_device test_dev;
	unsigned int cpu = smp_processor_id();

	tick_device_test_device_init(&test_dev, cpu, 100);
	tick_setup_oneshot(&test_dev.dev, tick_device_test_event_handler, 777);

	KUNIT_EXPECT_TRUE(test, test_dev.dev.event_handler ==
					tick_device_test_event_handler);
	KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_ONESHOT,
			test_dev.dev.state_use_accessors);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_dev.oneshot_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_dev.next_calls));
}

static void tick_device_state_test_setup_periodic(struct kunit *test)
{
	struct tick_device_test_device test_dev;
	unsigned int cpu = smp_processor_id();

	tick_device_test_device_init(&test_dev, cpu, 100);
	tick_setup_periodic(&test_dev.dev, 0);

	KUNIT_EXPECT_TRUE(test,
			  test_dev.dev.event_handler == tick_handle_periodic);
	KUNIT_EXPECT_TRUE(test, test_dev.dev.state_use_accessors ==
						CLOCK_EVT_STATE_PERIODIC ||
					test_dev.dev.state_use_accessors ==
						CLOCK_EVT_STATE_ONESHOT);
	if (test_dev.dev.state_use_accessors == CLOCK_EVT_STATE_ONESHOT)
		KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_dev.next_calls));
	else
		KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_dev.periodic_calls));
}

#ifdef CONFIG_RUST_TICK_DEVICE_STATE
static void tick_device_state_test_failure_recovery(struct kunit *test)
{
	struct tick_device_test_harness *harness;
	unsigned int failure;

	harness = tick_device_test_prepare_harness(test);
	harness->ctx.module_get_result = false;
	tick_check_new_device(&harness->candidate.dev);
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.module_get_calls);
	KUNIT_EXPECT_EQ(test, 0, harness->ctx.exchange_calls);
	KUNIT_EXPECT_PTR_EQ(test, &harness->current_dev.dev,
			    harness->td.evtdev);

	harness->ctx.module_get_result = true;
	failure = RUST_TICK_DEVICE_FAILURE_EXCHANGE;
	rust_tick_device_state_test_fail_next(failure);
	tick_check_new_device(&harness->candidate.dev);
	KUNIT_EXPECT_EQ(test, 2, harness->ctx.module_get_calls);
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.module_put_calls);
	KUNIT_EXPECT_EQ(test, 0, harness->ctx.exchange_calls);
	KUNIT_EXPECT_PTR_EQ(test, &harness->current_dev.dev,
			    harness->td.evtdev);
	KUNIT_EXPECT_EQ(test, 1, rust_tick_device_state_test_failure_count());

	tick_check_new_device(&harness->candidate.dev);
	KUNIT_EXPECT_EQ(test, 3, harness->ctx.module_get_calls);
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.module_put_calls);
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.exchange_calls);
	KUNIT_EXPECT_PTR_EQ(test, &harness->candidate.dev, harness->td.evtdev);
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.oneshot_notify_calls);
	KUNIT_EXPECT_GE(test, atomic_read(&harness->candidate.oneshot_calls),
			1);
	tick_device_test_finish_harness(harness);
}

static void tick_device_state_test_program_recovery(struct kunit *test)
{
	struct tick_device_test_harness *harness;
	ktime_t future;
	unsigned int failure;
	int ret;

	harness = tick_device_test_prepare_harness(test);
	harness->current_dev.dev.state_use_accessors = CLOCK_EVT_STATE_ONESHOT;
	future = ktime_get() + 5000000;
	failure = RUST_TICK_DEVICE_FAILURE_PROGRAM_EVENT;
	rust_tick_device_state_test_fail_next(failure);
	ret = tick_program_event(future, 0);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&harness->current_dev.next_calls));
	KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_ONESHOT,
			harness->current_dev.dev.state_use_accessors);
	KUNIT_EXPECT_EQ(test, 1, rust_tick_device_state_test_failure_count());

	ret = tick_program_event(future, 0);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&harness->current_dev.next_calls));
	tick_device_test_finish_harness(harness);
}

static void tick_device_state_test_freeze_resume(struct kunit *test)
{
	struct tick_device_test_harness *harness;

	harness = tick_device_test_prepare_harness(test);
	harness->ctx.online_cpus = 2;
	tick_freeze();
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.freeze_depth);
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&harness->current_dev.shutdown_calls));
	KUNIT_EXPECT_EQ(test, 0, harness->ctx.timekeeping_suspend_calls);

	harness->current_dev.dev.state_use_accessors = CLOCK_EVT_STATE_ONESHOT;
	tick_freeze();
	KUNIT_EXPECT_EQ(test, 2, harness->ctx.freeze_depth);
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.timekeeping_suspend_calls);
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.sched_clock_suspend_calls);
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.trace_freeze_calls);
	KUNIT_EXPECT_EQ(test, 2, harness->ctx.lockdep_calls);

	tick_unfreeze();
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.freeze_depth);
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.timekeeping_resume_calls);
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.sched_clock_resume_calls);
	KUNIT_EXPECT_EQ(test, 2, harness->ctx.trace_freeze_calls);
	KUNIT_EXPECT_EQ(test, 4, harness->ctx.lockdep_calls);

	tick_unfreeze();
	KUNIT_EXPECT_EQ(test, 0, harness->ctx.freeze_depth);
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.watchdog_calls);
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&harness->current_dev.resume_calls));
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.hrtimers_resume_calls);
	tick_device_test_finish_harness(harness);
}

static void tick_device_state_test_suspend_shutdown(struct kunit *test)
{
	struct tick_device_test_harness *harness;

	harness = tick_device_test_prepare_harness(test);
	tick_suspend();
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&harness->current_dev.shutdown_calls));
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.suspend_broadcast_calls);

	tick_resume();
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.resume_broadcast_calls);
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.resume_check_calls);
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&harness->current_dev.resume_calls));
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.hrtimers_resume_calls);

	tick_shutdown();
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.exchange_calls);
	KUNIT_EXPECT_NULL(test, harness->ctx.newdev);
	KUNIT_EXPECT_NULL(test, harness->td.evtdev);
	KUNIT_EXPECT_EQ(test, TICKDEV_MODE_PERIODIC, harness->td.mode);
	KUNIT_EXPECT_TRUE(test, harness->current_dev.dev.event_handler ==
					clockevents_handle_noop);
	tick_device_test_finish_harness(harness);
}

static void tick_device_state_test_oneshot_transition(struct kunit *test)
{
	struct tick_device_test_harness *harness;
	ktime_t future;
	int ret;

	harness = tick_device_test_prepare_harness(test);
	future = ktime_get() + 5000000;
	ret = tick_switch_to_oneshot(tick_device_test_event_handler);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, TICKDEV_MODE_ONESHOT, harness->td.mode);
	KUNIT_EXPECT_TRUE(test, harness->current_dev.dev.event_handler ==
					tick_device_test_event_handler);
	KUNIT_EXPECT_EQ(test, 1, harness->ctx.switch_oneshot_calls);
	KUNIT_EXPECT_EQ(test, 1, tick_oneshot_mode_active());

	ret = tick_program_event(KTIME_MAX, 0);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_ONESHOT_STOPPED,
			harness->current_dev.dev.state_use_accessors);
	KUNIT_EXPECT_EQ(test, KTIME_MAX, harness->current_dev.dev.next_event);

	ret = tick_program_event(future, 0);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_ONESHOT,
			harness->current_dev.dev.state_use_accessors);
	KUNIT_EXPECT_GE(test, atomic_read(&harness->current_dev.next_calls), 1);

#ifdef CONFIG_HIGH_RES_TIMERS
	harness->current_dev.dev.state_use_accessors = CLOCK_EVT_STATE_DETACHED;
	ret = tick_init_highres();
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, harness->current_dev.dev.event_handler ==
					hrtimer_interrupt);
#endif

	harness->current_dev.dev.features = 0;
	ret = tick_switch_to_oneshot(tick_device_test_event_handler);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	tick_device_test_finish_harness(harness);
}
#endif

struct tick_device_test_worker {
	struct tick_device_test_device current_dev;
	struct tick_device_test_device candidate;
	unsigned int cpu;
	atomic_t *errors;
	struct completion *started;
	struct completion *start;
	struct completion *done;
};

static int tick_device_test_worker_fn(void *data)
{
	struct tick_device_test_worker *worker = data;
	int round;

	if (set_cpus_allowed_ptr(current, cpumask_of(worker->cpu)))
		atomic_inc(worker->errors);
	complete(worker->started);
	wait_for_completion(worker->start);

	for (round = 0; round < TICK_DEVICE_TEST_ROUNDS; round++) {
		if (!tick_check_replacement(&worker->current_dev.dev,
					    &worker->candidate.dev))
			atomic_inc(worker->errors);
		cond_resched();
	}
	complete(worker->done);
	return 0;
}

struct tick_device_test_concurrency {
	struct tick_device_test_worker workers[TICK_DEVICE_TEST_WORKERS];
	struct task_struct *threads[TICK_DEVICE_TEST_WORKERS];
	struct completion started[TICK_DEVICE_TEST_WORKERS];
	struct completion done[TICK_DEVICE_TEST_WORKERS];
};

static void tick_device_state_test_concurrent_four_workers(struct kunit *test)
{
	struct tick_device_test_concurrency *state;
	struct completion start;
	atomic_t errors;
	int cpus[TICK_DEVICE_TEST_WORKERS];
	int cpu_count = 0;
	int i;
	int ret;
	int cpu;

	if (num_online_cpus() < 2)
		kunit_skip(test, "four-worker ordering requires multiple CPUs");

	state = kunit_kzalloc(test, sizeof(*state), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, state);
	atomic_set(&errors, 0);
	init_completion(&start);
	for_each_online_cpu(cpu) {
		cpus[cpu_count++] = cpu;
		if (cpu_count == TICK_DEVICE_TEST_WORKERS)
			break;
	}

	for (i = 0; i < TICK_DEVICE_TEST_WORKERS; i++) {
		state->workers[i].cpu = cpus[i % cpu_count];
		tick_device_test_device_init(&state->workers[i].current_dev,
					     state->workers[i].cpu, 100);
		tick_device_test_device_init(&state->workers[i].candidate,
					     state->workers[i].cpu, 200);
		state->workers[i].errors = &errors;
		state->workers[i].started = &state->started[i];
		state->workers[i].start = &start;
		state->workers[i].done = &state->done[i];
		init_completion(&state->started[i]);
		init_completion(&state->done[i]);
		state->threads[i] = kthread_run(tick_device_test_worker_fn,
						&state->workers[i],
						"tick-device-state-%d", i);
		KUNIT_ASSERT_FALSE(test, IS_ERR(state->threads[i]));
	}

	for (i = 0; i < TICK_DEVICE_TEST_WORKERS; i++)
		wait_for_completion(&state->started[i]);
	complete_all(&start);
	for (i = 0; i < TICK_DEVICE_TEST_WORKERS; i++) {
		wait_for_completion(&state->done[i]);
		ret = kthread_stop(state->threads[i]);
		KUNIT_EXPECT_EQ(test, 0, ret);
	}
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&errors));
}

static struct kunit_case tick_device_state_test_cases[] = {
	KUNIT_CASE(tick_device_state_test_selection),
	KUNIT_CASE(tick_device_state_test_setup_oneshot),
	KUNIT_CASE(tick_device_state_test_setup_periodic),
	KUNIT_CASE(tick_device_state_test_concurrent_four_workers),
#ifdef CONFIG_RUST_TICK_DEVICE_STATE
	KUNIT_CASE(tick_device_state_test_failure_recovery),
	KUNIT_CASE(tick_device_state_test_program_recovery),
	KUNIT_CASE(tick_device_state_test_freeze_resume),
	KUNIT_CASE(tick_device_state_test_suspend_shutdown),
	KUNIT_CASE(tick_device_state_test_oneshot_transition),
#endif
	{}
};

static struct kunit_suite tick_device_state_test_suite = {
	.name = "tick_device_state",
	.test_cases = tick_device_state_test_cases,
};

kunit_test_suite(tick_device_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for timer tick device state");
MODULE_LICENSE("GPL");
