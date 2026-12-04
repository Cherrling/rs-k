// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/cpuhplock.h>
#include <linux/delay.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/percpu.h>
#include <linux/sched.h>
#include <linux/slab.h>
#include <linux/timer.h>
#include <linux/timer-wheel-rust.h>

enum {
	TIMER_WHEEL_TEST_LEVEL_SIZE = 64,
	TIMER_WHEEL_TEST_GRAN_MASK = 7,
	TIMER_WHEEL_TEST_WORKERS = 4,
};

struct timer_wheel_test_expiry {
	struct timer_list timer;
	struct completion done;
	atomic_t *count;
	atomic_t *callback_cpu;
};

struct timer_wheel_test_rearm {
	struct timer_list timer;
	struct completion done;
	atomic_t count;
};

struct timer_wheel_test_concurrent {
	struct timer_list timer;
	atomic_t updates;
	atomic_t expiries;
};

static void timer_wheel_test_expiry_callback(struct timer_list *timer)
{
	struct timer_wheel_test_expiry *state =
		timer_container_of(state, timer, timer);

	atomic_inc(state->count);
	atomic_set(state->callback_cpu, raw_smp_processor_id());
	complete(&state->done);
}

static void timer_wheel_test_rearm_callback(struct timer_list *timer)
{
	struct timer_wheel_test_rearm *state =
		timer_container_of(state, timer, timer);

	if (atomic_inc_return(&state->count) < 3) {
		mod_timer(timer, jiffies + 1);
		return;
	}
	complete(&state->done);
}

static void timer_wheel_test_concurrent_callback(struct timer_list *timer)
{
	struct timer_wheel_test_concurrent *state =
		timer_container_of(state, timer, timer);

	atomic_inc(&state->expiries);
}

static int timer_wheel_test_concurrent_thread(void *data)
{
	struct timer_wheel_test_concurrent *state = data;

	while (!kthread_should_stop()) {
		mod_timer(&state->timer, jiffies + 2);
		atomic_inc(&state->updates);
		cpu_relax();
	}
	return 0;
}

static void timer_wheel_test_restore_cpu(void *data)
{
	unsigned int cpu = *(unsigned int *)data;

	if (!cpu_online(cpu))
		add_cpu(cpu);
}

static void timer_wheel_test_index(struct kunit *test)
{
#ifdef CONFIG_RUST_TIMER_WHEEL
	unsigned long bucket_expiry;
	unsigned long clk = jiffies;
	unsigned int index;
	bool selected;

	index = rust_timer_wheel_index(clk + 1, clk, &bucket_expiry);
	KUNIT_EXPECT_LT(test, index, TIMER_WHEEL_TEST_LEVEL_SIZE);
	KUNIT_EXPECT_TRUE(test, time_after_eq(bucket_expiry, clk + 1));

	index = rust_timer_wheel_index(clk - 1, clk, &bucket_expiry);
	KUNIT_EXPECT_EQ(test, clk & (TIMER_WHEEL_TEST_LEVEL_SIZE - 1), index);
	KUNIT_EXPECT_EQ(test, clk, bucket_expiry);

	index = rust_timer_wheel_index(clk + TIMER_NEXT_MAX_DELTA, clk,
				       &bucket_expiry);
	KUNIT_EXPECT_LT(test, index, TIMER_WHEEL_TEST_LEVEL_SIZE * 9);
	KUNIT_EXPECT_TRUE(test, time_before_eq(bucket_expiry,
					       clk + TIMER_NEXT_MAX_DELTA));

	selected = rust_timer_wheel_same_bucket_select(clk + 10, clk + 10, 0, 1,
						       2);
	KUNIT_EXPECT_TRUE(test, selected);
	selected = rust_timer_wheel_same_bucket_select(clk + 10, clk + 11, 0, 1,
						       2);
	KUNIT_EXPECT_FALSE(test, selected);
	selected = rust_timer_wheel_same_bucket_select(clk + 10, clk + 11, 0, 2,
						       2);
	KUNIT_EXPECT_TRUE(test, selected);
	selected = rust_timer_wheel_same_bucket_select(clk + 10, clk + 15, 2, 2,
						       1);
	KUNIT_EXPECT_TRUE(test, selected);
	selected =
		rust_timer_wheel_same_bucket_select(clk + 10, clk + 9, 2, 2, 1);
	KUNIT_EXPECT_FALSE(test, selected);

	clk &= ~(unsigned long)TIMER_WHEEL_TEST_GRAN_MASK;
	KUNIT_EXPECT_TRUE(test, rust_timer_wheel_recalc_stop_select(0, 1, clk));
	KUNIT_EXPECT_FALSE(test,
			   rust_timer_wheel_recalc_stop_select(0, -1, clk));
#else
	kunit_skip(test, "timer wheel plan helpers require native Rust");
#endif
}

#ifdef CONFIG_RUST_TIMER_WHEEL
static unsigned long round_ref(unsigned long j, int cpu, bool force_up,
			       unsigned long now)
{
	unsigned long original = j;
	int rem;

	j += cpu * 3;
	rem = j % HZ;
	if (rem < HZ / 4 && !force_up)
		j -= rem;
	else
		j = j - rem + HZ;
	j -= cpu * 3;

	return time_after(j, now) ? j : original;
}

static unsigned long round_rust(unsigned long j, int cpu, bool force_up,
				unsigned long now)
{
	return rust_timer_wheel_round_jiffies(j, cpu, force_up, now);
}
#endif

static void timer_wheel_test_state_rounding(struct kunit *test)
{
	struct timer_list timer = {};
#ifdef CONFIG_RUST_TIMER_WHEEL
	unsigned long now = jiffies;
	unsigned long values[] = {
		now + 10 * HZ + HZ / 8,
		now + 10 * HZ + HZ / 2,
		now - 1,
		~0UL - HZ / 8,
	};
	int cpus[] = { 0, 1, 7 };
	int cpu;
	int i;
	int force_up;
#endif

	timer_setup_on_stack(&timer, timer_wheel_test_concurrent_callback, 0);
	KUNIT_EXPECT_FALSE(test, timer_pending(&timer));
	KUNIT_EXPECT_TRUE(test, timer.function);
	KUNIT_EXPECT_EQ(test, raw_smp_processor_id(),
			timer.flags & TIMER_CPUMASK);
	timer_destroy_on_stack(&timer);

#ifdef CONFIG_RUST_TIMER_WHEEL
	for (i = 0; i < ARRAY_SIZE(values); i++) {
		for (cpu = 0; cpu < (int)ARRAY_SIZE(cpus); cpu++) {
			for (force_up = 0; force_up <= 1; force_up++) {
				unsigned long expected;
				unsigned long result;

				expected = round_ref(values[i], cpus[cpu],
						     force_up, now);
				result = round_rust(values[i], cpus[cpu],
						    force_up, now);
				KUNIT_EXPECT_EQ(test, expected, result);
			}
		}
	}
#else
	kunit_skip(test, "jiffy rounding checks require native Rust");
#endif
}

static void timer_wheel_test_delete_shutdown(struct kunit *test)
{
	struct timer_wheel_test_expiry state = {};
	atomic_t count = ATOMIC_INIT(0);
	atomic_t callback_cpu = ATOMIC_INIT(-1);

	state.count = &count;
	state.callback_cpu = &callback_cpu;
	init_completion(&state.done);
	timer_setup_on_stack(&state.timer, timer_wheel_test_expiry_callback, 0);

	KUNIT_EXPECT_EQ(test, 0,
			mod_timer_pending(&state.timer, jiffies + 100));
	KUNIT_EXPECT_FALSE(test, timer_pending(&state.timer));

	KUNIT_EXPECT_EQ(test, 0, mod_timer(&state.timer, jiffies + 100));
	KUNIT_EXPECT_TRUE(test, timer_pending(&state.timer));
	KUNIT_EXPECT_EQ(test, 1, timer_delete(&state.timer));
	KUNIT_EXPECT_FALSE(test, timer_pending(&state.timer));
	KUNIT_EXPECT_EQ(test, 0, timer_delete(&state.timer));

	KUNIT_EXPECT_EQ(test, 0, mod_timer(&state.timer, jiffies + 100));
	KUNIT_EXPECT_EQ(test, 1, timer_shutdown(&state.timer));
	KUNIT_EXPECT_FALSE(test, timer_pending(&state.timer));
	KUNIT_EXPECT_EQ(test, 0, mod_timer(&state.timer, jiffies + 100));
	KUNIT_EXPECT_FALSE(test, timer_pending(&state.timer));
	timer_destroy_on_stack(&state.timer);

	timer_setup_on_stack(&state.timer, timer_wheel_test_expiry_callback,
			     TIMER_PINNED);
	KUNIT_EXPECT_EQ(test, 0, mod_timer(&state.timer, jiffies + 100));
	KUNIT_EXPECT_EQ(test, 1, timer_delete_sync(&state.timer));
	KUNIT_EXPECT_EQ(test, 0, timer_delete_sync_try(&state.timer));
	KUNIT_EXPECT_EQ(test, 0, timer_delete_sync(&state.timer));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&count));

	timer_destroy_on_stack(&state.timer);
}

static void timer_wheel_test_expire(struct kunit *test)
{
	struct timer_wheel_test_expiry state = {};
	atomic_t count = ATOMIC_INIT(0);
	atomic_t callback_cpu = ATOMIC_INIT(-1);
	unsigned long timeout;
	int enqueue_cpu;

	state.count = &count;
	state.callback_cpu = &callback_cpu;
	init_completion(&state.done);
	timer_setup_on_stack(&state.timer, timer_wheel_test_expiry_callback,
			     TIMER_PINNED);

	enqueue_cpu = raw_smp_processor_id();
	KUNIT_ASSERT_EQ(test, 0, mod_timer(&state.timer, jiffies + 1));
	timeout = wait_for_completion_timeout(&state.done, 2 * HZ);
	KUNIT_EXPECT_GT(test, timeout, 0);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&count));
	KUNIT_EXPECT_EQ(test, enqueue_cpu, atomic_read(&callback_cpu));
	KUNIT_EXPECT_FALSE(test, timer_pending(&state.timer));
	KUNIT_EXPECT_EQ(test, 0, timer_delete_sync(&state.timer));

	timer_destroy_on_stack(&state.timer);
}

static void timer_wheel_test_rearm(struct kunit *test)
{
	struct timer_wheel_test_rearm state = {};
	unsigned long timeout;

	init_completion(&state.done);
	atomic_set(&state.count, 0);
	timer_setup_on_stack(&state.timer, timer_wheel_test_rearm_callback, 0);

	KUNIT_ASSERT_EQ(test, 0, mod_timer(&state.timer, jiffies + 1));
	timeout = wait_for_completion_timeout(&state.done, 3 * HZ);
	KUNIT_EXPECT_GT(test, timeout, 0);
	KUNIT_EXPECT_EQ(test, 3, atomic_read(&state.count));
	KUNIT_EXPECT_FALSE(test, timer_pending(&state.timer));

	timer_destroy_on_stack(&state.timer);
}

static void timer_wheel_test_remote_cpu(struct kunit *test)
{
	struct timer_wheel_test_expiry state = {};
	atomic_t count = ATOMIC_INIT(0);
	atomic_t callback_cpu = ATOMIC_INIT(-1);
	unsigned long timeout;
	int cpu;

	if (num_online_cpus() < 2)
		kunit_skip(test, "remote timer needs two online CPUs");
	cpu = cpumask_any_but(cpu_online_mask, raw_smp_processor_id());
	if (cpu >= nr_cpu_ids)
		kunit_skip(test, "remote timer needs another online CPU");

	state.count = &count;
	state.callback_cpu = &callback_cpu;
	init_completion(&state.done);
	timer_setup_on_stack(&state.timer, timer_wheel_test_expiry_callback,
			     TIMER_PINNED);

	state.timer.expires = jiffies + 1;
	add_timer_on(&state.timer, cpu);
	KUNIT_EXPECT_TRUE(test, timer_pending(&state.timer));
	KUNIT_EXPECT_TRUE(test, state.timer.flags & TIMER_PINNED);
	KUNIT_EXPECT_EQ(test, cpu, state.timer.flags & TIMER_CPUMASK);

	timeout = wait_for_completion_timeout(&state.done, 3 * HZ);
	KUNIT_EXPECT_GT(test, timeout, 0);
	KUNIT_EXPECT_EQ(test, cpu, atomic_read(&callback_cpu));
	KUNIT_EXPECT_EQ(test, 0, timer_delete_sync(&state.timer));

	timer_destroy_on_stack(&state.timer);
}

static void timer_wheel_test_concurrent_mod(struct kunit *test)
{
	struct timer_wheel_test_concurrent *state;
	struct task_struct *tasks[TIMER_WHEEL_TEST_WORKERS] = {};
	int i;

	state = kunit_kzalloc(test, sizeof(*state), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, state);
	timer_setup(&state->timer, timer_wheel_test_concurrent_callback, 0);

	for (i = 0; i < TIMER_WHEEL_TEST_WORKERS; i++) {
		tasks[i] = kthread_run(timer_wheel_test_concurrent_thread,
				       state, "timer-wheel-mod");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}

	msleep(100);
	KUNIT_EXPECT_GT(test, atomic_read(&state->updates), 0);
	for (i = 0; i < TIMER_WHEEL_TEST_WORKERS; i++)
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[i]));

	KUNIT_EXPECT_TRUE(test, timer_delete_sync(&state->timer) >= 0);
	KUNIT_EXPECT_FALSE(test, timer_pending(&state->timer));
}

static void timer_wheel_test_hotplug_migration(struct kunit *test)
{
	struct timer_wheel_test_expiry state = {};
	atomic_t count = ATOMIC_INIT(0);
	atomic_t callback_cpu = ATOMIC_INIT(-1);
	unsigned int *restore_cpu;
	unsigned int cpu;
	unsigned long timeout;

	if (num_online_cpus() < 2)
		kunit_skip(test, "hotplug migration needs two online CPUs");
	cpu = cpumask_last(cpu_online_mask);
	if (cpu == raw_smp_processor_id() || cpu == 0) {
		for_each_online_cpu(cpu) {
			if (cpu != raw_smp_processor_id() && cpu != 0)
				break;
		}
	}
	if (cpu >= nr_cpu_ids || cpu == raw_smp_processor_id() || cpu == 0)
		kunit_skip(test, "hotplug migration needs another online CPU");
	restore_cpu = kunit_kzalloc(test, sizeof(*restore_cpu), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, restore_cpu);
	*restore_cpu = cpu;

	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, timer_wheel_test_restore_cpu,
					 restore_cpu));
	state.count = &count;
	state.callback_cpu = &callback_cpu;
	init_completion(&state.done);
	timer_setup_on_stack(&state.timer, timer_wheel_test_expiry_callback,
			     TIMER_PINNED);

	state.timer.expires = jiffies + 3 * HZ;
	add_timer_on(&state.timer, cpu);
	KUNIT_ASSERT_TRUE(test, timer_pending(&state.timer));
	timeout = wait_for_completion_timeout(&state.done, HZ);
	KUNIT_EXPECT_EQ(test, 0, timeout);
	KUNIT_EXPECT_TRUE(test, timer_pending(&state.timer));
	KUNIT_ASSERT_EQ(test, 0, remove_cpu(cpu));
	KUNIT_EXPECT_FALSE(test, cpu_online(cpu));
	KUNIT_EXPECT_TRUE(test, timer_pending(&state.timer));
	KUNIT_EXPECT_NE(test, cpu, state.timer.flags & TIMER_CPUMASK);

	timeout = wait_for_completion_timeout(&state.done, 4 * HZ);
	KUNIT_EXPECT_GT(test, timeout, 0);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&count));
	KUNIT_EXPECT_NE(test, cpu, atomic_read(&callback_cpu));
	KUNIT_EXPECT_EQ(test, 0, timer_delete_sync(&state.timer));

	timer_destroy_on_stack(&state.timer);
}

static struct kunit_case timer_wheel_test_cases[] = {
	KUNIT_CASE(timer_wheel_test_index),
	KUNIT_CASE(timer_wheel_test_state_rounding),
	KUNIT_CASE(timer_wheel_test_delete_shutdown),
	KUNIT_CASE(timer_wheel_test_expire),
	KUNIT_CASE(timer_wheel_test_rearm),
	KUNIT_CASE(timer_wheel_test_remote_cpu),
	KUNIT_CASE(timer_wheel_test_concurrent_mod),
	KUNIT_CASE(timer_wheel_test_hotplug_migration),
	{}
};

static struct kunit_suite timer_wheel_test_suite = {
	.name = "timer_wheel",
	.test_cases = timer_wheel_test_cases,
};

kunit_test_suite(timer_wheel_test_suite);

MODULE_DESCRIPTION("KUnit tests for timer wheel state");
