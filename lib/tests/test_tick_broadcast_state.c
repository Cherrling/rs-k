// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/tick-broadcast-state-rust.h>

#define TICK_BROADCAST_TEST_WORKERS 4
#define TICK_BROADCAST_TEST_ROUNDS 256
#define TICKDEV_MODE_PERIODIC 0
#define TICKDEV_MODE_ONESHOT 1

struct tick_broadcast_test_worker {
	struct completion started;
	struct completion done;
	struct completion *go;
	int ret;
};

struct tick_broadcast_test_workers {
	struct completion go;
	struct tick_broadcast_test_worker worker[TICK_BROADCAST_TEST_WORKERS];
	struct task_struct *task[TICK_BROADCAST_TEST_WORKERS];
};

static void tick_broadcast_test_device_selection(struct kunit *test)
{
	unsigned int good = CLOCK_EVT_FEAT_ONESHOT | CLOCK_EVT_FEAT_DYNIRQ;

	KUNIT_EXPECT_TRUE(test, tick_broadcast_test_check_device(
					0, good, TICKDEV_MODE_ONESHOT, false, 0,
					100));
	KUNIT_EXPECT_TRUE(test, tick_broadcast_test_check_device(
					good, good, TICKDEV_MODE_ONESHOT, true,
					100, 200));
	KUNIT_EXPECT_FALSE(test, tick_broadcast_test_check_device(
					 good, good, TICKDEV_MODE_ONESHOT, true,
					 200, 200));
	KUNIT_EXPECT_FALSE(test, tick_broadcast_test_check_device(
					 0, CLOCK_EVT_FEAT_DUMMY,
					 TICKDEV_MODE_PERIODIC, false, 0, 100));
	KUNIT_EXPECT_FALSE(test, tick_broadcast_test_check_device(
					 0, CLOCK_EVT_FEAT_PERCPU,
					 TICKDEV_MODE_PERIODIC, false, 0, 100));
	KUNIT_EXPECT_FALSE(test, tick_broadcast_test_check_device(
					 0, CLOCK_EVT_FEAT_C3STOP,
					 TICKDEV_MODE_PERIODIC, false, 0, 100));
	KUNIT_EXPECT_FALSE(test,
			   tick_broadcast_test_check_device(
				   0, 0, TICKDEV_MODE_ONESHOT, false, 0, 100));
}

static void tick_broadcast_test_control_actions(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 1,
			tick_broadcast_test_control_action(
				TICK_BROADCAST_ON, false, false, false, false));
	KUNIT_EXPECT_EQ(test, 1,
			tick_broadcast_test_control_action(TICK_BROADCAST_FORCE,
							   false, false, false,
							   false));
	KUNIT_EXPECT_EQ(test, 0,
			tick_broadcast_test_control_action(
				TICK_BROADCAST_OFF, true, true, false, false));
	KUNIT_EXPECT_EQ(test, 2,
			tick_broadcast_test_control_action(
				TICK_BROADCAST_OFF, false, true, false, true));
	KUNIT_EXPECT_EQ(test, 3,
			tick_broadcast_test_control_action(
				TICK_BROADCAST_OFF, false, true, false, false));
	KUNIT_EXPECT_EQ(test, 4,
			tick_broadcast_test_control_action(TICK_BROADCAST_OFF,
							   false, false, false,
							   false));
}

static void tick_broadcast_test_enter_actions(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 1,
			tick_broadcast_test_enter_action(TICKDEV_MODE_PERIODIC,
							 true, false, false,
							 false));
	KUNIT_EXPECT_EQ(test, 2,
			tick_broadcast_test_enter_action(TICKDEV_MODE_PERIODIC,
							 false, false, false,
							 false));
	KUNIT_EXPECT_EQ(test, 1,
			tick_broadcast_test_enter_action(TICKDEV_MODE_ONESHOT,
							 false, true, false,
							 false));
	KUNIT_EXPECT_EQ(test, 3,
			tick_broadcast_test_enter_action(TICKDEV_MODE_ONESHOT,
							 false, false, true,
							 true));
	KUNIT_EXPECT_EQ(test, 2,
			tick_broadcast_test_enter_action(TICKDEV_MODE_ONESHOT,
							 false, false, true,
							 false));
	KUNIT_EXPECT_EQ(test, 0,
			tick_broadcast_test_enter_action(TICKDEV_MODE_ONESHOT,
							 false, false, false,
							 false));
}

static void tick_broadcast_test_exit_actions(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 0,
			tick_broadcast_test_exit_action(false, false, false,
							false));
	KUNIT_EXPECT_EQ(test, 0,
			tick_broadcast_test_exit_action(true, true, false,
							false));
	KUNIT_EXPECT_EQ(test, 0,
			tick_broadcast_test_exit_action(true, false, true,
							false));
	KUNIT_EXPECT_EQ(test, 2,
			tick_broadcast_test_exit_action(true, false, false,
							true));
	KUNIT_EXPECT_EQ(test, 3,
			tick_broadcast_test_exit_action(true, false, false,
							false));
}

static void tick_broadcast_test_uses_actions(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 1,
			tick_broadcast_test_uses_broadcast_action(
				false, 0, TICKDEV_MODE_PERIODIC, false, false));
	KUNIT_EXPECT_EQ(test, 2,
			tick_broadcast_test_uses_broadcast_action(
				true, 0, TICKDEV_MODE_ONESHOT, false, false));
	KUNIT_EXPECT_EQ(test, 0,
			tick_broadcast_test_uses_broadcast_action(
				true, 0, TICKDEV_MODE_PERIODIC, true, true));
	KUNIT_EXPECT_EQ(test, 3,
			tick_broadcast_test_uses_broadcast_action(
				true, 0, TICKDEV_MODE_PERIODIC, true, false));
	KUNIT_EXPECT_EQ(test, 4,
			tick_broadcast_test_uses_broadcast_action(
				true, 0, TICKDEV_MODE_PERIODIC, false, false));
}

static void tick_broadcast_test_hotplug_pull(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test,
			   tick_broadcast_test_dead_cpu_pull(false, false));
	KUNIT_EXPECT_FALSE(test,
			   tick_broadcast_test_dead_cpu_pull(false, true));
	KUNIT_EXPECT_TRUE(test, tick_broadcast_test_dead_cpu_pull(true, false));
	KUNIT_EXPECT_TRUE(test, tick_broadcast_test_dead_cpu_pull(true, true));
}

static int tick_broadcast_test_worker(void *data)
{
	struct tick_broadcast_test_worker *worker = data;
	int round;

	complete(&worker->started);
	wait_for_completion(worker->go);

	for (round = 0; round < TICK_BROADCAST_TEST_ROUNDS; round++) {
		if (tick_broadcast_test_control_action(TICK_BROADCAST_OFF,
						       false, false, false,
						       false) != 4 ||
		    tick_broadcast_test_enter_action(TICKDEV_MODE_ONESHOT,
						     false, false, false,
						     false) != 0 ||
		    tick_broadcast_test_exit_action(true, false, false,
						    false) != 3) {
			worker->ret = -EINVAL;
			break;
		}
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return worker->ret;
}

static void tick_broadcast_test_stop_workers(void *data)
{
	struct tick_broadcast_test_workers *workers = data;
	int i;

	complete_all(&workers->go);
	for (i = 0; i < TICK_BROADCAST_TEST_WORKERS; i++) {
		if (workers->task[i]) {
			kthread_stop(workers->task[i]);
			workers->task[i] = NULL;
		}
	}
}

static void tick_broadcast_test_concurrent_state(struct kunit *test)
{
	struct tick_broadcast_test_workers *workers;
	int ret;
	int i;

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	init_completion(&workers->go);
	ret = kunit_add_action_or_reset(test, tick_broadcast_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	for (i = 0; i < TICK_BROADCAST_TEST_WORKERS; i++) {
		init_completion(&workers->worker[i].started);
		init_completion(&workers->worker[i].done);
		workers->worker[i].go = &workers->go;
		workers->task[i] = kthread_create(tick_broadcast_test_worker,
						  &workers->worker[i],
						  "tick-bcast-test-%d", i);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, workers->task[i]);
		wake_up_process(workers->task[i]);
	}

	for (i = 0; i < TICK_BROADCAST_TEST_WORKERS; i++)
		wait_for_completion(&workers->worker[i].started);
	complete_all(&workers->go);

	for (i = 0; i < TICK_BROADCAST_TEST_WORKERS; i++) {
		wait_for_completion(&workers->worker[i].done);
		ret = kthread_stop(workers->task[i]);
		workers->task[i] = NULL;
		KUNIT_EXPECT_EQ(test, 0, ret);
	}
	kunit_remove_action(test, tick_broadcast_test_stop_workers, workers);
}

#ifdef CONFIG_RUST_TICK_BROADCAST_STATE
static void tick_broadcast_test_native_failures(struct kunit *test)
{
	rust_tick_broadcast_test_reset();

	rust_tick_broadcast_test_fail_next(RUST_TICK_BROADCAST_STAGE_INSTALL);
	tick_install_broadcast_device(NULL, 0);
	KUNIT_EXPECT_EQ(test, 1, rust_tick_broadcast_test_failure_count());

	rust_tick_broadcast_test_fail_next(RUST_TICK_BROADCAST_STAGE_CONTROL);
	tick_broadcast_control(TICK_BROADCAST_ON);
	KUNIT_EXPECT_EQ(test, 2, rust_tick_broadcast_test_failure_count());

	rust_tick_broadcast_test_fail_next(
		RUST_TICK_BROADCAST_STAGE_ONESHOT_ENTER);
	tick_broadcast_switch_to_oneshot();
	KUNIT_EXPECT_EQ(test, 3, rust_tick_broadcast_test_failure_count());

	rust_tick_broadcast_test_fail_next(RUST_TICK_BROADCAST_STAGE_HOTPLUG);
	hotplug_cpu__broadcast_tick_pull(0);
	KUNIT_EXPECT_EQ(test, 4, rust_tick_broadcast_test_failure_count());
}

static void tick_broadcast_test_native_stages(struct kunit *test)
{
	unsigned int stage;

	rust_tick_broadcast_test_reset();
	rust_tick_broadcast_test_observe_all();
	for (stage = 0; stage < RUST_TICK_BROADCAST_STAGE_COUNT; stage++)
		KUNIT_EXPECT_GE(test, rust_tick_broadcast_test_count(stage), 1);
}
#endif

static struct kunit_case tick_broadcast_test_cases[] = {
	KUNIT_CASE(tick_broadcast_test_device_selection),
	KUNIT_CASE(tick_broadcast_test_control_actions),
	KUNIT_CASE(tick_broadcast_test_enter_actions),
	KUNIT_CASE(tick_broadcast_test_exit_actions),
	KUNIT_CASE(tick_broadcast_test_uses_actions),
	KUNIT_CASE(tick_broadcast_test_hotplug_pull),
	KUNIT_CASE(tick_broadcast_test_concurrent_state),
#ifdef CONFIG_RUST_TICK_BROADCAST_STATE
	KUNIT_CASE(tick_broadcast_test_native_failures),
	KUNIT_CASE(tick_broadcast_test_native_stages),
#endif
	{}
};

static struct kunit_suite tick_broadcast_test_suite = {
	.name = "tick_broadcast_state",
	.test_cases = tick_broadcast_test_cases,
};

kunit_test_suite(tick_broadcast_test_suite);

MODULE_DESCRIPTION("KUnit tests for timer tick broadcast state");
MODULE_LICENSE("GPL");
