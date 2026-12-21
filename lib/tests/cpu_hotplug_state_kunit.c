// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/cpu-hotplug-state-rust.h>
#include <linux/cpu.h>
#include <linux/kthread.h>
#include <linux/sched.h>

#define CPU_HOTPLUG_WORKERS 4
#define CPU_HOTPLUG_REPEATS 64
#define CPU_HOTPLUG_TIMEOUT (5 * HZ)

struct cpu_hotplug_worker {
	struct completion ready;
	struct completion go;
	struct completion done;
	int loops;
	int errors;
};

static int cpu_hotplug_nonpresent_cpu(void)
{
	return cpumask_next_zero(-1, cpu_present_mask);
}

static struct cpuhp_cpu_state cpu_hotplug_fake_state(enum cpuhp_state state,
						     enum cpuhp_state target,
						     bool bringup)
{
	struct cpuhp_cpu_state st = {
		.state = state,
		.target = target,
		.fail = CPUHP_INVALID,
		.thread = NULL,
		.should_run = false,
		.rollback = false,
		.single = false,
		.bringup = bringup,
		.node = NULL,
		.last = NULL,
		.cb_state = CPUHP_INVALID,
		.result = 0,
	};

	return st;
}

static int cpu_hotplug_safe_down_expectation(int nonpresent)
{
	return num_online_cpus() == 1 ? -EBUSY :
					_cpu_down(nonpresent, 0, CPUHP_OFFLINE);
}

static void cpu_hotplug_state_next_state(struct kunit *test)
{
	struct cpuhp_cpu_state st =
		cpu_hotplug_fake_state(CPUHP_OFFLINE, CPUHP_ONLINE, true);
	enum cpuhp_state state = CPUHP_INVALID;

	KUNIT_EXPECT_TRUE(test,
			  cpuhp_next_state(true, &state, &st, CPUHP_ONLINE));
	KUNIT_EXPECT_GT(test, state, CPUHP_OFFLINE);
	KUNIT_EXPECT_LT(test, state, CPUHP_ONLINE);
	KUNIT_EXPECT_EQ(test, state, st.state);

	st = cpu_hotplug_fake_state(CPUHP_ONLINE, CPUHP_OFFLINE, false);
	state = CPUHP_INVALID;
	KUNIT_EXPECT_TRUE(test,
			  cpuhp_next_state(false, &state, &st, CPUHP_OFFLINE));
	KUNIT_EXPECT_GT(test, state, CPUHP_OFFLINE);
	KUNIT_EXPECT_LT(test, state, CPUHP_ONLINE);
	KUNIT_EXPECT_EQ(test, state, st.state + 1);
}

static void cpu_hotplug_state_callbacks_noop(struct kunit *test)
{
	struct cpuhp_cpu_state st =
		cpu_hotplug_fake_state(CPUHP_ONLINE, CPUHP_ONLINE, true);

	KUNIT_EXPECT_EQ(test, 0, cpuhp_up_callbacks(0, &st, CPUHP_ONLINE));

	st = cpu_hotplug_fake_state(CPUHP_OFFLINE, CPUHP_OFFLINE, false);
	KUNIT_EXPECT_EQ(test, 0, cpuhp_down_callbacks(0, &st, CPUHP_OFFLINE));
}

static void cpu_hotplug_state_empty_issue(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 0,
			cpuhp_issue_call(0, CPUHP_OFFLINE, true, NULL));
}

static void cpu_hotplug_state_rollback_zero(struct kunit *test)
{
	cpuhp_rollback_install(0, CPUHP_CREATE_THREADS, NULL);
}

static void cpu_hotplug_state_online_idle_noop(struct kunit *test)
{
	cpuhp_online_idle(CPUHP_OFFLINE);
}

static void cpu_hotplug_state_up_nonpresent(struct kunit *test)
{
	int cpu = cpu_hotplug_nonpresent_cpu();

	KUNIT_ASSERT_GE(test, cpu, 0);
	KUNIT_EXPECT_EQ(test, -EINVAL, _cpu_up(cpu, 0, CPUHP_ONLINE));
}

static void cpu_hotplug_state_up_online_noop(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 0, _cpu_up(0, 0, CPUHP_ONLINE));
}

static void cpu_hotplug_state_down_safe(struct kunit *test)
{
	int cpu = cpu_hotplug_nonpresent_cpu();
	int expected;

	KUNIT_ASSERT_GE(test, cpu, 0);
	expected = num_online_cpus() == 1 ? -EBUSY : -EINVAL;
	KUNIT_EXPECT_EQ(test, expected, _cpu_down(cpu, 0, CPUHP_OFFLINE));
}

static int cpu_hotplug_worker(void *data)
{
	struct cpu_hotplug_worker *worker = data;
	struct cpuhp_cpu_state up =
		cpu_hotplug_fake_state(CPUHP_ONLINE, CPUHP_ONLINE, true);
	struct cpuhp_cpu_state down =
		cpu_hotplug_fake_state(CPUHP_OFFLINE, CPUHP_OFFLINE, false);
	int nonpresent = cpu_hotplug_nonpresent_cpu();
	int expected_down = num_online_cpus() == 1 ? -EBUSY : -EINVAL;
	int round;

	complete(&worker->ready);
	wait_for_completion(&worker->go);

	for (round = 0; round < CPU_HOTPLUG_REPEATS; round++) {
		enum cpuhp_state state = CPUHP_INVALID;
		struct cpuhp_cpu_state scan = cpu_hotplug_fake_state(
			CPUHP_OFFLINE, CPUHP_ONLINE, true);

		if (!cpuhp_next_state(true, &state, &scan, CPUHP_ONLINE) ||
		    state <= CPUHP_OFFLINE || state >= CPUHP_ONLINE ||
		    scan.state != state)
			worker->errors++;
		if (cpuhp_up_callbacks(0, &up, CPUHP_ONLINE))
			worker->errors++;
		if (cpuhp_down_callbacks(0, &down, CPUHP_OFFLINE))
			worker->errors++;
		if (cpuhp_issue_call(0, CPUHP_OFFLINE, true, NULL))
			worker->errors++;
		if (_cpu_up(0, 0, CPUHP_ONLINE))
			worker->errors++;
		if (nonpresent < 0 ||
		    _cpu_up(nonpresent, 0, CPUHP_ONLINE) != -EINVAL)
			worker->errors++;
		if (nonpresent < 0 ||
		    _cpu_down(nonpresent, 0, CPUHP_OFFLINE) != expected_down)
			worker->errors++;

		cpuhp_rollback_install(0, CPUHP_CREATE_THREADS, NULL);
		cpuhp_online_idle(CPUHP_OFFLINE);
		worker->loops++;
		cond_resched();
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		cond_resched();
	return 0;
}

static void cpu_hotplug_state_concurrent(struct kunit *test)
{
	struct cpu_hotplug_worker *workers;
	struct task_struct *tasks[CPU_HOTPLUG_WORKERS] = {};
	unsigned long timeout;
	int started = 0;
	int i;

	workers = kunit_kcalloc(test, CPU_HOTPLUG_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	for (i = 0; i < CPU_HOTPLUG_WORKERS; i++) {
		init_completion(&workers[i].ready);
		init_completion(&workers[i].go);
		init_completion(&workers[i].done);
		tasks[i] = kthread_run(cpu_hotplug_worker, &workers[i],
				       "cpu-hotplug-%d", i);
		if (IS_ERR_OR_NULL(tasks[i])) {
			tasks[i] = NULL;
			break;
		}
		started++;
	}

	KUNIT_EXPECT_EQ(test, CPU_HOTPLUG_WORKERS, started);
	for (i = 0; i < started; i++) {
		timeout = wait_for_completion_timeout(&workers[i].ready,
						      CPU_HOTPLUG_TIMEOUT);
		KUNIT_EXPECT_NE(test, 0UL, timeout);
		complete(&workers[i].go);
	}
	for (i = 0; i < started; i++) {
		timeout = wait_for_completion_timeout(&workers[i].done,
						      CPU_HOTPLUG_TIMEOUT);
		KUNIT_EXPECT_NE(test, 0UL, timeout);
	}
	for (i = 0; i < started; i++)
		kthread_stop(tasks[i]);
	for (i = 0; i < started; i++) {
		KUNIT_EXPECT_EQ(test, workers[i].loops, CPU_HOTPLUG_REPEATS);
		KUNIT_EXPECT_EQ(test, 0, workers[i].errors);
	}
}

static void cpu_hotplug_state_repeat(struct kunit *test)
{
	int cpu = cpu_hotplug_nonpresent_cpu();
	int round;

	KUNIT_ASSERT_GE(test, cpu, 0);
	for (round = 0; round < CPU_HOTPLUG_REPEATS; round++) {
		struct cpuhp_cpu_state up = cpu_hotplug_fake_state(
			CPUHP_ONLINE, CPUHP_ONLINE, true);
		struct cpuhp_cpu_state down = cpu_hotplug_fake_state(
			CPUHP_OFFLINE, CPUHP_OFFLINE, false);
		enum cpuhp_state state = CPUHP_INVALID;
		struct cpuhp_cpu_state scan = cpu_hotplug_fake_state(
			CPUHP_OFFLINE, CPUHP_ONLINE, true);

		KUNIT_EXPECT_TRUE(test, cpuhp_next_state(true, &state, &scan,
							 CPUHP_ONLINE));
		KUNIT_EXPECT_EQ(test, 0,
				cpuhp_up_callbacks(0, &up, CPUHP_ONLINE));
		KUNIT_EXPECT_EQ(test, 0,
				cpuhp_down_callbacks(0, &down, CPUHP_OFFLINE));
		KUNIT_EXPECT_EQ(test, 0,
				cpuhp_issue_call(0, CPUHP_OFFLINE, true, NULL));
		KUNIT_EXPECT_EQ(test, 0, _cpu_up(0, 0, CPUHP_ONLINE));
		KUNIT_EXPECT_EQ(test, -EINVAL, _cpu_up(cpu, 0, CPUHP_ONLINE));
		KUNIT_EXPECT_EQ(test, cpu_hotplug_safe_down_expectation(cpu),
				_cpu_down(cpu, 0, CPUHP_OFFLINE));
		cpuhp_rollback_install(0, CPUHP_CREATE_THREADS, NULL);
		cpuhp_online_idle(CPUHP_OFFLINE);
	}
}

#ifdef CONFIG_RUST_CPU_HOTPLUG_STATE
static void cpu_hotplug_state_direct_entries(struct kunit *test)
{
	struct cpuhp_cpu_state up =
		cpu_hotplug_fake_state(CPUHP_ONLINE, CPUHP_ONLINE, true);
	struct cpuhp_cpu_state down =
		cpu_hotplug_fake_state(CPUHP_OFFLINE, CPUHP_OFFLINE, false);
	struct cpuhp_cpu_state scan =
		cpu_hotplug_fake_state(CPUHP_OFFLINE, CPUHP_ONLINE, true);
	enum cpuhp_state state = CPUHP_INVALID;
	int cpu = cpu_hotplug_nonpresent_cpu();

	KUNIT_ASSERT_GE(test, cpu, 0);
	rust_cpu_hotplug_test_scope(true);
	rust_cpu_hotplug_test_reset();
	rust_cpu_hotplug_test_capture(true);
	KUNIT_EXPECT_TRUE(test,
			  cpuhp_next_state(true, &state, &scan, CPUHP_ONLINE));
	KUNIT_EXPECT_EQ(test, 0, cpuhp_up_callbacks(0, &up, CPUHP_ONLINE));
	KUNIT_EXPECT_EQ(test, 0, cpuhp_down_callbacks(0, &down, CPUHP_OFFLINE));
	KUNIT_EXPECT_EQ(test, 0,
			cpuhp_issue_call(0, CPUHP_OFFLINE, true, NULL));
	cpuhp_rollback_install(0, CPUHP_CREATE_THREADS, NULL);
	KUNIT_EXPECT_EQ(test, -EINVAL, _cpu_up(cpu, 0, CPUHP_ONLINE));
	KUNIT_EXPECT_EQ(test, num_online_cpus() == 1 ? -EBUSY : -EINVAL,
			_cpu_down(cpu, 0, CPUHP_OFFLINE));
	cpuhp_online_idle(CPUHP_OFFLINE);
	rust_cpu_hotplug_test_capture(false);

	KUNIT_EXPECT_GT(test,
			rust_cpu_hotplug_test_count(
				RUST_CPU_HOTPLUG_TEST_ENTRY_NEXT_STATE,
				RUST_CPU_HOTPLUG_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_cpu_hotplug_test_count(
				RUST_CPU_HOTPLUG_TEST_ENTRY_UP_CALLBACKS,
				RUST_CPU_HOTPLUG_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_cpu_hotplug_test_count(
				RUST_CPU_HOTPLUG_TEST_ENTRY_DOWN_CALLBACKS,
				RUST_CPU_HOTPLUG_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_cpu_hotplug_test_count(
				RUST_CPU_HOTPLUG_TEST_ENTRY_ISSUE_CALL,
				RUST_CPU_HOTPLUG_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_cpu_hotplug_test_count(
				RUST_CPU_HOTPLUG_TEST_ENTRY_ROLLBACK_INSTALL,
				RUST_CPU_HOTPLUG_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_cpu_hotplug_test_count(
				RUST_CPU_HOTPLUG_TEST_ENTRY_CPU_UP,
				RUST_CPU_HOTPLUG_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_cpu_hotplug_test_count(
				RUST_CPU_HOTPLUG_TEST_ENTRY_CPU_DOWN,
				RUST_CPU_HOTPLUG_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_cpu_hotplug_test_count(
				RUST_CPU_HOTPLUG_TEST_ENTRY_ONLINE_IDLE,
				RUST_CPU_HOTPLUG_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_EQ(test, 0, rust_cpu_hotplug_test_failure_count());
}

static void cpu_hotplug_state_failure_matrix(struct kunit *test)
{
	u32 entry;
	u32 stage;

	rust_cpu_hotplug_test_scope(true);
	for (entry = RUST_CPU_HOTPLUG_TEST_ENTRY_NEXT_STATE;
	     entry <= RUST_CPU_HOTPLUG_TEST_ENTRY_COUNT; entry++) {
		for (stage = RUST_CPU_HOTPLUG_TEST_STAGE_ENTRY;
		     stage <= RUST_CPU_HOTPLUG_TEST_STAGE_PROGRESS; stage++) {
			rust_cpu_hotplug_test_reset();
			KUNIT_EXPECT_TRUE(test,
					  rust_cpu_hotplug_test_state_clear());
			rust_cpu_hotplug_test_fail_next(entry, stage);
			KUNIT_EXPECT_FALSE(test,
					   rust_cpu_hotplug_test_state_clear());
			rust_cpu_hotplug_test_exercise(entry);

			KUNIT_EXPECT_EQ(test, 1,
					rust_cpu_hotplug_test_failure_count());
			KUNIT_EXPECT_GT(
				test,
				rust_cpu_hotplug_test_count(
					entry,
					RUST_CPU_HOTPLUG_TEST_STAGE_ENTRY),
				0);
			KUNIT_EXPECT_GT(
				test,
				rust_cpu_hotplug_test_count(
					entry,
					RUST_CPU_HOTPLUG_TEST_STAGE_ROLLBACK),
				0);
			KUNIT_EXPECT_EQ(
				test, 0,
				rust_cpu_hotplug_test_count(
					entry,
					RUST_CPU_HOTPLUG_TEST_STAGE_COMPLETE));
		}
	}
}

static void cpu_hotplug_state_multi_rollback(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test, rust_cpu_hotplug_test_multi_rollback());
}

static void cpu_hotplug_state_stage_order(struct kunit *test)
{
	u32 entry;

	rust_cpu_hotplug_test_scope(true);
	rust_cpu_hotplug_test_reset();
	rust_cpu_hotplug_test_observe_all();
	for (entry = RUST_CPU_HOTPLUG_TEST_ENTRY_NEXT_STATE;
	     entry <= RUST_CPU_HOTPLUG_TEST_ENTRY_COUNT; entry++) {
		KUNIT_EXPECT_GT(test,
				rust_cpu_hotplug_test_count(
					entry,
					RUST_CPU_HOTPLUG_TEST_STAGE_ENTRY),
				0);
		KUNIT_EXPECT_GT(test,
				rust_cpu_hotplug_test_count(
					entry,
					RUST_CPU_HOTPLUG_TEST_STAGE_PROGRESS),
				0);
		KUNIT_EXPECT_GT(test,
				rust_cpu_hotplug_test_count(
					entry,
					RUST_CPU_HOTPLUG_TEST_STAGE_COMPLETE),
				0);
		KUNIT_EXPECT_EQ(test, 0,
				rust_cpu_hotplug_test_count(
					entry,
					RUST_CPU_HOTPLUG_TEST_STAGE_ROLLBACK));
	}
	KUNIT_EXPECT_EQ(test, 0, rust_cpu_hotplug_test_failure_count());
}
#endif

static struct kunit_case cpu_hotplug_state_cases[] = {
	KUNIT_CASE(cpu_hotplug_state_next_state),
	KUNIT_CASE(cpu_hotplug_state_callbacks_noop),
	KUNIT_CASE(cpu_hotplug_state_empty_issue),
	KUNIT_CASE(cpu_hotplug_state_rollback_zero),
	KUNIT_CASE(cpu_hotplug_state_online_idle_noop),
	KUNIT_CASE(cpu_hotplug_state_up_nonpresent),
	KUNIT_CASE(cpu_hotplug_state_up_online_noop),
	KUNIT_CASE(cpu_hotplug_state_down_safe),
	KUNIT_CASE(cpu_hotplug_state_concurrent),
	KUNIT_CASE(cpu_hotplug_state_repeat),
#ifdef CONFIG_RUST_CPU_HOTPLUG_STATE
	KUNIT_CASE(cpu_hotplug_state_direct_entries),
	KUNIT_CASE(cpu_hotplug_state_failure_matrix),
	KUNIT_CASE(cpu_hotplug_state_multi_rollback),
	KUNIT_CASE(cpu_hotplug_state_stage_order),
#endif
	{}
};

static struct kunit_suite cpu_hotplug_state_suite = {
	.name = "cpu_hotplug_state",
	.test_cases = cpu_hotplug_state_cases,
};

kunit_test_suite(cpu_hotplug_state_suite);
