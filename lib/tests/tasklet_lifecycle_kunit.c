// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/delay.h>
#include <linux/jiffies.h>
#include <linux/tasklet-rust.h>

#define TASKLET_TEST_TIMEOUT (5 * HZ)
#define TASKLET_TEST_SELF_REQUEUE 3

struct tasklet_lifecycle_test_item {
	struct tasklet_struct tasklet;
	atomic_t runs;
	atomic_t requeue_limit;
	struct completion done;
	unsigned long data;
};

static void tasklet_lifecycle_test_callback(struct tasklet_struct *tasklet)
{
	struct tasklet_lifecycle_test_item *item =
		container_of(tasklet, struct tasklet_lifecycle_test_item, tasklet);
	int runs = atomic_inc_return(&item->runs);

	complete(&item->done);
	if (runs < atomic_read(&item->requeue_limit))
		tasklet_schedule(tasklet);
}

static void tasklet_lifecycle_test_legacy(unsigned long data)
{
	struct tasklet_lifecycle_test_item *item = (void *)data;

	atomic_inc(&item->runs);
	complete(&item->done);
}

static void tasklet_lifecycle_test_noop(struct tasklet_struct *tasklet)
{
	(void)tasklet;
}

static void
tasklet_lifecycle_test_init(struct tasklet_lifecycle_test_item *item)
{
	memset(item, 0, sizeof(*item));
	tasklet_setup(&item->tasklet, tasklet_lifecycle_test_callback);
	atomic_set(&item->runs, 0);
	atomic_set(&item->requeue_limit, 1);
	init_completion(&item->done);
}

static bool tasklet_wait_done(struct tasklet_lifecycle_test_item *item)
{
	return wait_for_completion_timeout(&item->done, TASKLET_TEST_TIMEOUT);
}

static void tasklet_lifecycle_test_wait(struct kunit *test,
					struct tasklet_lifecycle_test_item *item)
{
	KUNIT_ASSERT_TRUE(test, tasklet_wait_done(item));
	tasklet_kill(&item->tasklet);
}

#ifdef CONFIG_RUST_TASKLET_LIFECYCLE
static void
tasklet_expect_count_eq(struct kunit *test, unsigned int stage,
			unsigned int expected)
{
	KUNIT_EXPECT_EQ(test, rust_tasklet_test_count(stage), expected);
}

static void
tasklet_expect_count_gt(struct kunit *test, unsigned int stage,
			unsigned int minimum)
{
	KUNIT_EXPECT_GT(test, rust_tasklet_test_count(stage), minimum);
}

static void
tasklet_expect_count_ge(struct kunit *test, unsigned int stage,
			unsigned int minimum)
{
	KUNIT_EXPECT_GE(test, rust_tasklet_test_count(stage), minimum);
}

static bool tasklet_wait_stage(unsigned int stage, unsigned int minimum)
{
	unsigned long deadline = jiffies + TASKLET_TEST_TIMEOUT;

	do {
		if (rust_tasklet_test_count(stage) >= minimum)
			return true;
		msleep(20);
	} while (time_before(jiffies, deadline));

	return false;
}
#endif

static void tasklet_lifecycle_test_callback_mode(struct kunit *test)
{
	struct tasklet_lifecycle_test_item item;

#ifdef CONFIG_RUST_TASKLET_LIFECYCLE
	rust_tasklet_test_reset();
#endif
	tasklet_lifecycle_test_init(&item);
	tasklet_schedule(&item.tasklet);
	tasklet_lifecycle_test_wait(test, &item);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&item.runs));

#ifdef CONFIG_RUST_TASKLET_LIFECYCLE
	tasklet_expect_count_gt(test, RUST_TASKLET_STAGE_SCHEDULE_APPEND, 0);
	tasklet_expect_count_gt(test, RUST_TASKLET_STAGE_SCHEDULE_RAISE, 0);
	tasklet_expect_count_gt(test, RUST_TASKLET_STAGE_ACTION_INVOKE, 0);
#endif
}

static void tasklet_lifecycle_test_legacy_mode(struct kunit *test)
{
	struct tasklet_lifecycle_test_item item;

#ifdef CONFIG_RUST_TASKLET_LIFECYCLE
	rust_tasklet_test_reset();
#endif
	memset(&item, 0, sizeof(item));
	item.data = (unsigned long)&item;
	tasklet_init(&item.tasklet, tasklet_lifecycle_test_legacy,
		     item.data);
	atomic_set(&item.runs, 0);
	init_completion(&item.done);

	tasklet_schedule(&item.tasklet);
	tasklet_lifecycle_test_wait(test, &item);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&item.runs));

#ifdef CONFIG_RUST_TASKLET_LIFECYCLE
	tasklet_expect_count_eq(test, RUST_TASKLET_STAGE_LEGACY_INIT, 1);
	tasklet_expect_count_gt(test, RUST_TASKLET_STAGE_ACTION_INVOKE, 0);
#endif
}

static void tasklet_lifecycle_test_duplicate(struct kunit *test)
{
	struct tasklet_lifecycle_test_item item;
	unsigned long flags;

#ifdef CONFIG_RUST_TASKLET_LIFECYCLE
	rust_tasklet_test_reset();
#endif
	tasklet_lifecycle_test_init(&item);
	local_irq_save(flags);
	tasklet_schedule(&item.tasklet);
	tasklet_schedule(&item.tasklet);
	local_irq_restore(flags);

	tasklet_lifecycle_test_wait(test, &item);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&item.runs));
}

static void tasklet_softirq_state_schedule_test(struct kunit *test)
{
	struct tasklet_lifecycle_test_item item;
	unsigned long flags;

	tasklet_lifecycle_test_init(&item);
	local_irq_save(flags);
	tasklet_schedule(&item.tasklet);
	KUNIT_EXPECT_TRUE(test,
			  test_bit(TASKLET_STATE_SCHED, &item.tasklet.state));
	tasklet_schedule(&item.tasklet);
	KUNIT_EXPECT_TRUE(test,
			  test_bit(TASKLET_STATE_SCHED, &item.tasklet.state));
	local_irq_restore(flags);

	tasklet_lifecycle_test_wait(test, &item);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&item.runs));
}

static void tasklet_softirq_state_trylock_test(struct kunit *test)
{
	struct tasklet_struct tasklet = {};

	tasklet_setup(&tasklet, tasklet_lifecycle_test_noop);
	KUNIT_EXPECT_EQ(test, tasklet_trylock(&tasklet), 1);
#if defined(CONFIG_SMP) || defined(CONFIG_PREEMPT_RT)
	KUNIT_EXPECT_EQ(test, tasklet_trylock(&tasklet), 0);
	tasklet_unlock(&tasklet);
#endif
	KUNIT_EXPECT_EQ(test, tasklet_trylock(&tasklet), 1);
	tasklet_unlock(&tasklet);
}

static void tasklet_softirq_state_disable_enable_test(struct kunit *test)
{
	struct tasklet_struct tasklet = {};

	tasklet_setup(&tasklet, tasklet_lifecycle_test_noop);
	tasklet_disable_nosync(&tasklet);
	KUNIT_EXPECT_EQ(test, atomic_read(&tasklet.count), 1);
	tasklet_enable(&tasklet);
	KUNIT_EXPECT_EQ(test, atomic_read(&tasklet.count), 0);

	tasklet_disable(&tasklet);
	KUNIT_EXPECT_EQ(test, atomic_read(&tasklet.count), 1);
	tasklet_enable(&tasklet);
	KUNIT_EXPECT_EQ(test, atomic_read(&tasklet.count), 0);

	tasklet_disable_in_atomic(&tasklet);
	KUNIT_EXPECT_EQ(test, atomic_read(&tasklet.count), 1);
	tasklet_enable(&tasklet);
	KUNIT_EXPECT_EQ(test, atomic_read(&tasklet.count), 0);
}

static void tasklet_lifecycle_test_self_requeue(struct kunit *test)
{
	struct tasklet_lifecycle_test_item item;
	unsigned int index;

#ifdef CONFIG_RUST_TASKLET_LIFECYCLE
	rust_tasklet_test_reset();
#endif
	tasklet_lifecycle_test_init(&item);
	atomic_set(&item.requeue_limit, TASKLET_TEST_SELF_REQUEUE);
	tasklet_schedule(&item.tasklet);
	for (index = 1; index < TASKLET_TEST_SELF_REQUEUE; index++)
		KUNIT_ASSERT_TRUE(test, tasklet_wait_done(&item));
	KUNIT_ASSERT_TRUE(test, tasklet_wait_done(&item));
	tasklet_kill(&item.tasklet);
	KUNIT_EXPECT_EQ(test, TASKLET_TEST_SELF_REQUEUE,
			atomic_read(&item.runs));

#ifdef CONFIG_RUST_TASKLET_LIFECYCLE
	tasklet_expect_count_ge(test, RUST_TASKLET_STAGE_SCHEDULE_APPEND,
				TASKLET_TEST_SELF_REQUEUE);
#endif
}

static void tasklet_lifecycle_test_schedule_on_cpu(void *data)
{
	tasklet_schedule(data);
}

static void tasklet_lifecycle_test_concurrent(struct kunit *test)
{
	struct tasklet_lifecycle_test_item item;

#ifdef CONFIG_RUST_TASKLET_LIFECYCLE
	rust_tasklet_test_reset();
#endif
	tasklet_lifecycle_test_init(&item);
	on_each_cpu(tasklet_lifecycle_test_schedule_on_cpu, &item.tasklet, 1);
	tasklet_lifecycle_test_wait(test, &item);
	KUNIT_EXPECT_GE(test, atomic_read(&item.runs), 1);

#ifdef CONFIG_RUST_TASKLET_LIFECYCLE
	tasklet_expect_count_ge(test, RUST_TASKLET_STAGE_SCHEDULE_ENTRY, 1);
#endif
}

static void tasklet_lifecycle_test_high_priority(struct kunit *test)
{
	struct tasklet_lifecycle_test_item item;

#ifdef CONFIG_RUST_TASKLET_LIFECYCLE
	rust_tasklet_test_reset();
#endif
	tasklet_lifecycle_test_init(&item);
	tasklet_hi_schedule(&item.tasklet);
	tasklet_lifecycle_test_wait(test, &item);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&item.runs));

#ifdef CONFIG_RUST_TASKLET_LIFECYCLE
	KUNIT_EXPECT_TRUE(test,
			  tasklet_wait_stage(RUST_TASKLET_STAGE_ACTION_INVOKE, 1));
#endif
}

static void tasklet_lifecycle_test_kill_restart(struct kunit *test)
{
	struct tasklet_lifecycle_test_item item;

#ifdef CONFIG_RUST_TASKLET_LIFECYCLE
	rust_tasklet_test_reset();
#endif
	tasklet_lifecycle_test_init(&item);
	tasklet_kill(&item.tasklet);

	tasklet_schedule(&item.tasklet);
	tasklet_lifecycle_test_wait(test, &item);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&item.runs));

	reinit_completion(&item.done);
	tasklet_schedule(&item.tasklet);
	KUNIT_ASSERT_TRUE(test, tasklet_wait_done(&item));
	tasklet_kill(&item.tasklet);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&item.runs));

#ifdef CONFIG_RUST_TASKLET_LIFECYCLE
	tasklet_expect_count_ge(test, RUST_TASKLET_STAGE_KILL_WAIT_SCHED, 2);
	tasklet_expect_count_ge(test, RUST_TASKLET_STAGE_KILL_CLEAR, 2);
#endif
}

static struct kunit_case tasklet_lifecycle_test_cases[] = {
	KUNIT_CASE(tasklet_lifecycle_test_callback_mode),
	KUNIT_CASE(tasklet_lifecycle_test_legacy_mode),
	KUNIT_CASE(tasklet_lifecycle_test_duplicate),
	KUNIT_CASE(tasklet_softirq_state_schedule_test),
	KUNIT_CASE(tasklet_softirq_state_trylock_test),
	KUNIT_CASE(tasklet_softirq_state_disable_enable_test),
	KUNIT_CASE(tasklet_lifecycle_test_self_requeue),
	KUNIT_CASE(tasklet_lifecycle_test_concurrent),
	KUNIT_CASE(tasklet_lifecycle_test_high_priority),
	KUNIT_CASE(tasklet_lifecycle_test_kill_restart),
	{}
};

static struct kunit_suite tasklet_lifecycle_test_suite = {
	.name = "tasklet_lifecycle",
	.test_cases = tasklet_lifecycle_test_cases,
};

kunit_test_suite(tasklet_lifecycle_test_suite);

MODULE_DESCRIPTION("KUnit tests for tasklet lifecycle");
MODULE_LICENSE("GPL");
