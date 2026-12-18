// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/sched.h>

#include <linux/clockevent-state-rust.h>

#include "../../kernel/time/tick-internal.h"

#define W7_CE_WORKERS 4
#define W7_CE_ROUNDS 64

struct w7_ce_test_device {
	struct clock_event_device dev;
	atomic_t periodic_calls;
	atomic_t oneshot_calls;
	atomic_t shutdown_calls;
	atomic_t stopped_calls;
	atomic_t next_calls;
	atomic_t ktime_calls;
	atomic_t resume_calls;
	atomic_t suspend_calls;
	atomic_t warm_resume_calls;
	atomic_t callback_result;
	atomic_t next_failures;
	atomic_t last_cycles;
	ktime_t last_expiry;
};

static struct w7_ce_test_device *w7_ce_from_dev(struct clock_event_device *dev)
{
	return container_of(dev, struct w7_ce_test_device, dev);
}

static int w7_ce_set_periodic(struct clock_event_device *dev)
{
	struct w7_ce_test_device *test_dev = w7_ce_from_dev(dev);

	atomic_inc(&test_dev->periodic_calls);
	return atomic_read(&test_dev->callback_result);
}

static int w7_ce_set_oneshot(struct clock_event_device *dev)
{
	struct w7_ce_test_device *test_dev = w7_ce_from_dev(dev);

	atomic_inc(&test_dev->oneshot_calls);
	return atomic_read(&test_dev->callback_result);
}

static int w7_ce_set_shutdown(struct clock_event_device *dev)
{
	struct w7_ce_test_device *test_dev = w7_ce_from_dev(dev);

	atomic_inc(&test_dev->shutdown_calls);
	return atomic_read(&test_dev->callback_result);
}

static int w7_ce_set_oneshot_stopped(struct clock_event_device *dev)
{
	struct w7_ce_test_device *test_dev = w7_ce_from_dev(dev);

	atomic_inc(&test_dev->stopped_calls);
	return atomic_read(&test_dev->callback_result);
}

static int w7_ce_set_next_event(unsigned long cycles,
				struct clock_event_device *dev)
{
	struct w7_ce_test_device *test_dev = w7_ce_from_dev(dev);
	int calls;

	calls = atomic_inc_return(&test_dev->next_calls);
	atomic_set(&test_dev->last_cycles, cycles);
	if (calls <= atomic_read(&test_dev->next_failures))
		return -EIO;
	return atomic_read(&test_dev->callback_result);
}

static int w7_ce_set_next_ktime(ktime_t expires, struct clock_event_device *dev)
{
	struct w7_ce_test_device *test_dev = w7_ce_from_dev(dev);

	atomic_inc(&test_dev->ktime_calls);
	test_dev->last_expiry = expires;
	return atomic_read(&test_dev->callback_result);
}

static int w7_ce_tick_resume(struct clock_event_device *dev)
{
	struct w7_ce_test_device *test_dev = w7_ce_from_dev(dev);

	atomic_inc(&test_dev->resume_calls);
	return atomic_read(&test_dev->callback_result);
}

static void w7_ce_suspend(struct clock_event_device *dev)
{
	struct w7_ce_test_device *test_dev = w7_ce_from_dev(dev);

	atomic_inc(&test_dev->suspend_calls);
}

static void w7_ce_warm_resume(struct clock_event_device *dev)
{
	struct w7_ce_test_device *test_dev = w7_ce_from_dev(dev);

	atomic_inc(&test_dev->warm_resume_calls);
}

static void w7_ce_device_init(struct w7_ce_test_device *test_dev,
			      const char *name)
{
	memset(test_dev, 0, sizeof(*test_dev));
	test_dev->dev.name = name;
	test_dev->dev.features = CLOCK_EVT_FEAT_PERIODIC |
				 CLOCK_EVT_FEAT_ONESHOT;
	test_dev->dev.set_next_event = w7_ce_set_next_event;
	test_dev->dev.set_next_ktime = w7_ce_set_next_ktime;
	test_dev->dev.set_state_periodic = w7_ce_set_periodic;
	test_dev->dev.set_state_oneshot = w7_ce_set_oneshot;
	test_dev->dev.set_state_oneshot_stopped = w7_ce_set_oneshot_stopped;
	test_dev->dev.set_state_shutdown = w7_ce_set_shutdown;
	test_dev->dev.tick_resume = w7_ce_tick_resume;
	test_dev->dev.suspend = w7_ce_suspend;
	test_dev->dev.resume = w7_ce_warm_resume;
	test_dev->dev.state_use_accessors = CLOCK_EVT_STATE_DETACHED;
	test_dev->dev.mult = 1;
	test_dev->dev.shift = 0;
	test_dev->dev.min_delta_ticks = 10;
	test_dev->dev.max_delta_ticks = 1000;
	test_dev->dev.min_delta_ns = 5000;
	test_dev->dev.max_delta_ns = 100000;
	INIT_LIST_HEAD(&test_dev->dev.list);
	atomic_set(&test_dev->periodic_calls, 0);
	atomic_set(&test_dev->oneshot_calls, 0);
	atomic_set(&test_dev->shutdown_calls, 0);
	atomic_set(&test_dev->stopped_calls, 0);
	atomic_set(&test_dev->next_calls, 0);
	atomic_set(&test_dev->ktime_calls, 0);
	atomic_set(&test_dev->resume_calls, 0);
	atomic_set(&test_dev->suspend_calls, 0);
	atomic_set(&test_dev->warm_resume_calls, 0);
	atomic_set(&test_dev->callback_result, 0);
	atomic_set(&test_dev->next_failures, 0);
	atomic_set(&test_dev->last_cycles, 0);
	test_dev->last_expiry = 0;
}

#ifdef CONFIG_RUST_CLOCKEVENT_STATE
static void w7_ce_reset_active(void *data)
{
	clockevent_state_test_set_active_device(NULL);
	clockevent_state_test_set_active_unbind(NULL);
	clockevent_state_test_set_active_global(false);
	rust_clockevent_state_test_reset();
}

static int w7_ce_add_reset_action(struct kunit *test)
{
	return kunit_add_action_or_reset(test, w7_ce_reset_active, NULL);
}
#endif

static void w7_ce_test_delta_conversion(struct kunit *test)
{
	struct w7_ce_test_device test_dev;

	w7_ce_device_init(&test_dev, "w7-ce-delta");
	test_dev.dev.mult = 1;
	test_dev.dev.shift = 0;
	KUNIT_EXPECT_EQ(test, 1000ULL, clockevent_delta2ns(0, &test_dev.dev));
	KUNIT_EXPECT_EQ(test, 1000ULL, clockevent_delta2ns(999, &test_dev.dev));
	KUNIT_EXPECT_EQ(test, 1000ULL,
			clockevent_delta2ns(1000, &test_dev.dev));
	KUNIT_EXPECT_EQ(test, 1001ULL,
			clockevent_delta2ns(1001, &test_dev.dev));

	test_dev.dev.mult = 1000;
	test_dev.dev.shift = 10;
	KUNIT_EXPECT_EQ(test, 1024002ULL,
			clockevent_delta2ns(1000001, &test_dev.dev));

	test_dev.dev.mult = 1;
	test_dev.dev.shift = 1;
	KUNIT_EXPECT_EQ(test, ~0ULL, clockevent_delta2ns(~0UL, &test_dev.dev));
}

static void w7_ce_test_state_transitions(struct kunit *test)
{
	struct w7_ce_test_device test_dev;

	w7_ce_device_init(&test_dev, "w7-ce-state");
	test_dev.dev.state_use_accessors = CLOCK_EVT_STATE_PERIODIC;

	clockevents_switch_state(&test_dev.dev, CLOCK_EVT_STATE_SHUTDOWN);
	KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_SHUTDOWN,
			test_dev.dev.state_use_accessors);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_dev.shutdown_calls));

	clockevents_switch_state(&test_dev.dev, CLOCK_EVT_STATE_SHUTDOWN);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_dev.shutdown_calls));

	clockevents_switch_state(&test_dev.dev, CLOCK_EVT_STATE_PERIODIC);
	KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_PERIODIC,
			test_dev.dev.state_use_accessors);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_dev.periodic_calls));

	clockevents_switch_state(&test_dev.dev, CLOCK_EVT_STATE_ONESHOT);
	KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_ONESHOT,
			test_dev.dev.state_use_accessors);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_dev.oneshot_calls));

	test_dev.dev.next_event_forced = 1;
	atomic_set(&test_dev.callback_result, -EIO);
	clockevents_switch_state(&test_dev.dev, CLOCK_EVT_STATE_SHUTDOWN);
	KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_ONESHOT,
			test_dev.dev.state_use_accessors);
	KUNIT_EXPECT_EQ(test, 0U, test_dev.dev.next_event_forced);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&test_dev.shutdown_calls));

	atomic_set(&test_dev.callback_result, 0);
	clockevents_switch_state(&test_dev.dev,
				 CLOCK_EVT_STATE_ONESHOT_STOPPED);
	KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_ONESHOT_STOPPED,
			test_dev.dev.state_use_accessors);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_dev.stopped_calls));

	test_dev.dev.set_state_shutdown = NULL;
	clockevents_switch_state(&test_dev.dev, CLOCK_EVT_STATE_SHUTDOWN);
	KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_SHUTDOWN,
			test_dev.dev.state_use_accessors);

	test_dev.dev.features = 0;
	clockevents_switch_state(&test_dev.dev, CLOCK_EVT_STATE_PERIODIC);
	KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_SHUTDOWN,
			test_dev.dev.state_use_accessors);

	test_dev.dev.features = CLOCK_EVT_FEAT_DUMMY;
	clockevents_switch_state(&test_dev.dev, CLOCK_EVT_STATE_ONESHOT);
	KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_ONESHOT,
			test_dev.dev.state_use_accessors);
}

static void w7_ce_test_shutdown_and_resume(struct kunit *test)
{
	struct w7_ce_test_device test_dev;

	w7_ce_device_init(&test_dev, "w7-ce-resume");
	test_dev.dev.state_use_accessors = CLOCK_EVT_STATE_ONESHOT;
	test_dev.dev.next_event = 1234;
	test_dev.dev.next_event_forced = 1;

	clockevents_shutdown(&test_dev.dev);
	KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_SHUTDOWN,
			test_dev.dev.state_use_accessors);
	KUNIT_EXPECT_EQ(test, KTIME_MAX, test_dev.dev.next_event);
	KUNIT_EXPECT_EQ(test, 0U, test_dev.dev.next_event_forced);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_dev.shutdown_calls));

	atomic_set(&test_dev.callback_result, -EIO);
	KUNIT_EXPECT_EQ(test, -EIO, clockevents_tick_resume(&test_dev.dev));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_dev.resume_calls));

	test_dev.dev.tick_resume = NULL;
	KUNIT_EXPECT_EQ(test, 0, clockevents_tick_resume(&test_dev.dev));

	test_dev.dev.state_use_accessors = CLOCK_EVT_STATE_ONESHOT;
	clockevents_handle_noop(&test_dev.dev);
	KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_ONESHOT,
			test_dev.dev.state_use_accessors);
}

static void w7_ce_test_program_event(struct kunit *test)
{
	struct w7_ce_test_device test_dev;
	ktime_t expires;

	w7_ce_device_init(&test_dev, "w7-ce-program");
	test_dev.dev.state_use_accessors = CLOCK_EVT_STATE_SHUTDOWN;
	KUNIT_EXPECT_EQ(test, 0,
			clockevents_program_event(&test_dev.dev, 42, false));
	KUNIT_EXPECT_EQ(test, 42LL, test_dev.dev.next_event);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&test_dev.next_calls));

	test_dev.dev.state_use_accessors = CLOCK_EVT_STATE_ONESHOT;
	test_dev.dev.features |= CLOCK_EVT_FEAT_HRTIMER;
	atomic_set(&test_dev.callback_result, -EIO);
	KUNIT_EXPECT_EQ(test, -EIO,
			clockevents_program_event(&test_dev.dev, 77, false));
	KUNIT_EXPECT_EQ(test, 77LL, test_dev.last_expiry);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_dev.ktime_calls));
	test_dev.dev.features &= ~CLOCK_EVT_FEAT_HRTIMER;
	atomic_set(&test_dev.callback_result, 0);
	test_dev.dev.next_event_forced = 0;

	expires = ktime_add_ns(ktime_get(), 100000);
	KUNIT_EXPECT_EQ(test, 0,
			clockevents_program_event(&test_dev.dev, expires,
						  false));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_dev.next_calls));
	KUNIT_EXPECT_GT(test, atomic_read(&test_dev.last_cycles), 5000);
	KUNIT_EXPECT_EQ(test, 0U, test_dev.dev.next_event_forced);

	atomic_set(&test_dev.next_calls, 0);
	atomic_set(&test_dev.next_failures, 1);
	expires = ktime_add_ns(ktime_get(), 100000);
	KUNIT_EXPECT_EQ(test, 0,
			clockevents_program_event(&test_dev.dev, expires,
						  false));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&test_dev.next_calls));
	KUNIT_EXPECT_EQ(test, 1U, test_dev.dev.next_event_forced);

	atomic_set(&test_dev.next_calls, 0);
	atomic_set(&test_dev.next_failures, 0);
	test_dev.dev.next_event_forced = 0;
	KUNIT_EXPECT_EQ(test, -ETIME,
			clockevents_program_event(&test_dev.dev, 0, false));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&test_dev.next_calls));

	KUNIT_EXPECT_EQ(test, 0,
			clockevents_program_event(&test_dev.dev, 0, true));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_dev.next_calls));
	KUNIT_EXPECT_EQ(test, 1U, test_dev.dev.next_event_forced);
}

static void w7_ce_test_update_and_exchange(struct kunit *test)
{
	struct w7_ce_test_device test_dev;

	w7_ce_device_init(&test_dev, "w7-ce-update");
	test_dev.dev.state_use_accessors = CLOCK_EVT_STATE_SHUTDOWN;

	KUNIT_EXPECT_EQ(test, 0, clockevents_update_freq(&test_dev.dev, 100));
	KUNIT_EXPECT_NE(test, 0ULL, test_dev.dev.min_delta_ns);
	KUNIT_EXPECT_NE(test, 0ULL, test_dev.dev.max_delta_ns);

	test_dev.dev.state_use_accessors = CLOCK_EVT_STATE_PERIODIC;
	KUNIT_EXPECT_EQ(test, 0, __clockevents_update_freq(&test_dev.dev, 100));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_dev.periodic_calls));

	test_dev.dev.state_use_accessors = CLOCK_EVT_STATE_DETACHED;
	test_dev.dev.next_event = 100;
	test_dev.dev.next_event_forced = 1;
	clockevents_exchange_device(NULL, &test_dev.dev);
	KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_SHUTDOWN,
			test_dev.dev.state_use_accessors);
	KUNIT_EXPECT_EQ(test, KTIME_MAX, test_dev.dev.next_event);
	KUNIT_EXPECT_EQ(test, 0U, test_dev.dev.next_event_forced);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_dev.shutdown_calls));
}

static void w7_ce_test_policy_actions(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 0U,
			clockevent_state_test_register_action(true, true,
							      false));
	KUNIT_EXPECT_EQ(test, 3U,
			clockevent_state_test_register_action(false, true,
							      false));
	KUNIT_EXPECT_EQ(test, 2U,
			clockevent_state_test_register_action(false, false,
							      false));
	KUNIT_EXPECT_EQ(test, 12U,
			clockevent_state_test_register_action(true, true,
							      true));

	KUNIT_EXPECT_EQ(test, 0,
			clockevent_state_test_unbind_action(true, true));
	KUNIT_EXPECT_EQ(test, -EAGAIN,
			clockevent_state_test_unbind_action(false, true));
	KUNIT_EXPECT_EQ(test, -EBUSY,
			clockevent_state_test_unbind_action(false, false));

	KUNIT_EXPECT_EQ(test, 0U,
			clockevent_state_test_offline_action(false, true, false,
							     true));
	KUNIT_EXPECT_EQ(test, 1U,
			clockevent_state_test_offline_action(true, true, false,
							     true));
	KUNIT_EXPECT_EQ(test, 2U,
			clockevent_state_test_offline_action(true, true, false,
							     false));
	KUNIT_EXPECT_EQ(test, 0U,
			clockevent_state_test_offline_action(true, true, true,
							     true));
}

struct w7_ce_worker {
	struct w7_ce_test_device test_dev;
	struct completion started;
	struct completion done;
	struct completion *go;
	int ret;
};

struct w7_ce_workers {
	struct completion go;
	struct w7_ce_worker worker[W7_CE_WORKERS];
	struct task_struct *task[W7_CE_WORKERS];
};

static int w7_ce_worker_fn(void *data)
{
	struct w7_ce_worker *worker = data;
	unsigned int round;

	complete(&worker->started);
	wait_for_completion(worker->go);
	worker->ret = 0;
	for (round = 0; round < W7_CE_ROUNDS; round++) {
		unsigned long flags;
		ktime_t expires;

		local_irq_save(flags);
		clockevents_switch_state(&worker->test_dev.dev,
					 CLOCK_EVT_STATE_PERIODIC);
		clockevents_switch_state(&worker->test_dev.dev,
					 CLOCK_EVT_STATE_ONESHOT);
		expires = ktime_add_ns(ktime_get(), 100000);
		if (clockevents_program_event(&worker->test_dev.dev, expires,
					      false))
			worker->ret = -EIO;
		clockevents_shutdown(&worker->test_dev.dev);
		local_irq_restore(flags);
		if (worker->ret)
			break;
	}
	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return worker->ret;
}

static void w7_ce_stop_workers(void *data)
{
	struct w7_ce_workers *workers = data;
	unsigned int index;

	complete_all(&workers->go);
	for (index = 0; index < W7_CE_WORKERS; index++) {
		if (workers->task[index]) {
			kthread_stop(workers->task[index]);
			workers->task[index] = NULL;
		}
	}
}

static void w7_ce_test_concurrent(struct kunit *test)
{
	struct w7_ce_workers *workers;
	unsigned int index;
	int ret;

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	init_completion(&workers->go);
	ret = kunit_add_action_or_reset(test, w7_ce_stop_workers, workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	for (index = 0; index < W7_CE_WORKERS; index++) {
		w7_ce_device_init(&workers->worker[index].test_dev,
				  "w7-ce-worker");
		init_completion(&workers->worker[index].started);
		init_completion(&workers->worker[index].done);
		workers->worker[index].go = &workers->go;
		workers->task[index] = kthread_create(w7_ce_worker_fn,
						      &workers->worker[index],
						      "w7-ce-worker-%u", index);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, workers->task[index]);
		wake_up_process(workers->task[index]);
	}

	for (index = 0; index < W7_CE_WORKERS; index++)
		wait_for_completion(&workers->worker[index].started);
	complete_all(&workers->go);

	for (index = 0; index < W7_CE_WORKERS; index++) {
		wait_for_completion(&workers->worker[index].done);
		ret = kthread_stop(workers->task[index]);
		workers->task[index] = NULL;
		KUNIT_EXPECT_EQ(test, 0, ret);
		KUNIT_EXPECT_EQ(test, W7_CE_ROUNDS,
				atomic_read(&workers->worker[index]
						     .test_dev.periodic_calls));
		KUNIT_EXPECT_EQ(test, W7_CE_ROUNDS,
				atomic_read(&workers->worker[index]
						     .test_dev.oneshot_calls));
		KUNIT_EXPECT_EQ(test, W7_CE_ROUNDS,
				atomic_read(&workers->worker[index]
						     .test_dev.shutdown_calls));
		KUNIT_EXPECT_EQ(
			test, W7_CE_ROUNDS,
			atomic_read(
				&workers->worker[index].test_dev.next_calls));
		KUNIT_EXPECT_EQ(
			test, CLOCK_EVT_STATE_SHUTDOWN,
			workers->worker[index].test_dev.dev.state_use_accessors);
	}
	kunit_remove_action(test, w7_ce_stop_workers, workers);
}

#ifdef CONFIG_RUST_CLOCKEVENT_STATE

static void w7_ce_invoke_injected(struct kunit *test, u32 entry,
				  struct w7_ce_test_device *test_dev,
				  struct ce_unbind *cu)
{
	switch (entry) {
	case RUST_CLOCKEVENT_ENTRY_DELTA2NS:
		KUNIT_EXPECT_EQ(test, 1000ULL,
				clockevent_delta2ns(1, &test_dev->dev));
		break;
	case RUST_CLOCKEVENT_ENTRY_SWITCH_STATE:
		test_dev->dev.state_use_accessors = CLOCK_EVT_STATE_ONESHOT;
		clockevents_switch_state(&test_dev->dev,
					 CLOCK_EVT_STATE_SHUTDOWN);
		KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_ONESHOT,
				test_dev->dev.state_use_accessors);
		break;
	case RUST_CLOCKEVENT_ENTRY_SHUTDOWN:
		test_dev->dev.state_use_accessors = CLOCK_EVT_STATE_ONESHOT;
		clockevents_shutdown(&test_dev->dev);
		KUNIT_EXPECT_EQ(test, CLOCK_EVT_STATE_ONESHOT,
				test_dev->dev.state_use_accessors);
		break;
	case RUST_CLOCKEVENT_ENTRY_TICK_RESUME:
		KUNIT_EXPECT_EQ(test, -EINVAL,
				clockevents_tick_resume(&test_dev->dev));
		break;
	case RUST_CLOCKEVENT_ENTRY_PROGRAM_EVENT:
		test_dev->dev.state_use_accessors = CLOCK_EVT_STATE_ONESHOT;
		test_dev->dev.next_event = 7;
		KUNIT_EXPECT_EQ(test, -ETIME,
				clockevents_program_event(&test_dev->dev, 42,
							  false));
		KUNIT_EXPECT_EQ(test, 7LL, test_dev->dev.next_event);
		break;
	case RUST_CLOCKEVENT_ENTRY_TRY_UNBIND:
		KUNIT_EXPECT_EQ(test, -EINVAL,
				__clockevents_try_unbind(&test_dev->dev, 0));
		break;
	case RUST_CLOCKEVENT_ENTRY_UNBIND_CALLBACK:
		__clockevents_unbind(cu);
		KUNIT_EXPECT_EQ(test, -ENODEV, cu->res);
		break;
	case RUST_CLOCKEVENT_ENTRY_UNBIND:
		KUNIT_EXPECT_EQ(test, -EINVAL,
				clockevents_unbind(&test_dev->dev, 0));
		break;
	case RUST_CLOCKEVENT_ENTRY_UNBIND_DEVICE:
		KUNIT_EXPECT_EQ(test, -EINVAL,
				clockevents_unbind_device(&test_dev->dev, 0));
		break;
	case RUST_CLOCKEVENT_ENTRY_REGISTER_DEVICE:
		clockevents_register_device(&test_dev->dev);
		break;
	case RUST_CLOCKEVENT_ENTRY_CONFIG_AND_REGISTER:
		clockevents_config_and_register(&test_dev->dev, 100, 10, 1000);
		break;
	case RUST_CLOCKEVENT_ENTRY_UPDATE_FREQ_PRIVATE:
		KUNIT_EXPECT_EQ(test, -EINVAL,
				__clockevents_update_freq(&test_dev->dev, 100));
		break;
	case RUST_CLOCKEVENT_ENTRY_UPDATE_FREQ:
		KUNIT_EXPECT_EQ(test, -EINVAL,
				clockevents_update_freq(&test_dev->dev, 100));
		break;
	case RUST_CLOCKEVENT_ENTRY_HANDLE_NOOP:
		clockevents_handle_noop(&test_dev->dev);
		break;
	case RUST_CLOCKEVENT_ENTRY_EXCHANGE_PRIVATE:
		__clockevents_exchange_device(NULL, &test_dev->dev);
		break;
	case RUST_CLOCKEVENT_ENTRY_EXCHANGE_DEVICE:
		clockevents_exchange_device(NULL, &test_dev->dev);
		break;
	case RUST_CLOCKEVENT_ENTRY_SUSPEND:
		clockevents_suspend();
		break;
	case RUST_CLOCKEVENT_ENTRY_RESUME:
		clockevents_resume();
		break;
	case RUST_CLOCKEVENT_ENTRY_OFFLINE_CPU:
		tick_offline_cpu(0);
		break;
	default:
		KUNIT_FAIL(test, "unknown clock-event entry");
	}
}

static void w7_ce_test_native_failure_entries(struct kunit *test)
{
	struct w7_ce_test_device test_dev;
	struct ce_unbind cu = {
		.ce = &test_dev.dev,
		.res = -ENODEV,
	};
	u32 entry;
	int ret;

	w7_ce_device_init(&test_dev, "w7-ce-failure");
	ret = w7_ce_add_reset_action(test);
	KUNIT_ASSERT_EQ(test, 0, ret);
	rust_clockevent_state_test_reset();

	for (entry = 1; entry <= RUST_CLOCKEVENT_ENTRY_COUNT; entry++) {
		if (entry == RUST_CLOCKEVENT_ENTRY_UNBIND_CALLBACK)
			clockevent_state_test_set_active_unbind(&cu);
		else if (entry == RUST_CLOCKEVENT_ENTRY_SUSPEND ||
			 entry == RUST_CLOCKEVENT_ENTRY_RESUME ||
			 entry == RUST_CLOCKEVENT_ENTRY_OFFLINE_CPU)
			clockevent_state_test_set_active_global(true);
		else
			clockevent_state_test_set_active_device(&test_dev.dev);

		rust_clockevent_state_test_fail_next(entry);
		w7_ce_invoke_injected(test, entry, &test_dev, &cu);
		KUNIT_EXPECT_EQ(test, entry,
				rust_clockevent_state_test_failures());
		KUNIT_EXPECT_GT(test,
				rust_clockevent_state_test_count(
					entry, RUST_CLOCKEVENT_STAGE_ROLLBACK),
				0U);
		KUNIT_EXPECT_EQ(test, 0U,
				rust_clockevent_state_test_count(
					entry, RUST_CLOCKEVENT_STAGE_COMPLETE));
		KUNIT_EXPECT_TRUE(test,
				  rust_clockevent_state_test_state_clear());
	}

	KUNIT_EXPECT_TRUE(test, rust_clockevent_state_test_observe_all());
}

static void w7_ce_test_native_progress_rollback(struct kunit *test)
{
	struct w7_ce_test_device test_dev;
	int ret;

	w7_ce_device_init(&test_dev, "w7-ce-progress");
	ret = w7_ce_add_reset_action(test);
	KUNIT_ASSERT_EQ(test, 0, ret);
	rust_clockevent_state_test_reset();
	clockevent_state_test_set_active_device(&test_dev.dev);
	test_dev.dev.state_use_accessors = CLOCK_EVT_STATE_ONESHOT;
	test_dev.dev.next_event = 9;
	rust_clockevent_state_test_fail_stage(
		RUST_CLOCKEVENT_ENTRY_PROGRAM_EVENT,
		RUST_CLOCKEVENT_STAGE_PROGRESS);

	KUNIT_EXPECT_EQ(test, -ETIME,
			clockevents_program_event(&test_dev.dev, 99, false));
	KUNIT_EXPECT_EQ(test, 9LL, test_dev.dev.next_event);
	KUNIT_EXPECT_EQ(test, 1U, rust_clockevent_state_test_failures());
	KUNIT_EXPECT_GT(test,
			rust_clockevent_state_test_count(
				RUST_CLOCKEVENT_ENTRY_PROGRAM_EVENT,
				RUST_CLOCKEVENT_STAGE_ROLLBACK),
			0U);
	KUNIT_EXPECT_EQ(test, 0U,
			rust_clockevent_state_test_count(
				RUST_CLOCKEVENT_ENTRY_PROGRAM_EVENT,
				RUST_CLOCKEVENT_STAGE_COMPLETE));
	KUNIT_EXPECT_TRUE(test, rust_clockevent_state_test_state_clear());
}

#endif /* CONFIG_RUST_CLOCKEVENT_STATE */

static struct kunit_case clockevent_state_test_cases[] = {
	KUNIT_CASE(w7_ce_test_delta_conversion),
	KUNIT_CASE(w7_ce_test_state_transitions),
	KUNIT_CASE(w7_ce_test_shutdown_and_resume),
	KUNIT_CASE(w7_ce_test_program_event),
	KUNIT_CASE(w7_ce_test_update_and_exchange),
	KUNIT_CASE(w7_ce_test_policy_actions),
	KUNIT_CASE(w7_ce_test_concurrent),
#ifdef CONFIG_RUST_CLOCKEVENT_STATE
	KUNIT_CASE(w7_ce_test_native_failure_entries),
	KUNIT_CASE(w7_ce_test_native_progress_rollback),
#endif
	{}
};

static struct kunit_suite clockevent_state_test_suite = {
	.name = "clockevent-state",
	.test_cases = clockevent_state_test_cases,
};

kunit_test_suite(clockevent_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for clock event state");
MODULE_LICENSE("GPL");
