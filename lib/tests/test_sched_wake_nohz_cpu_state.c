// SPDX-License-Identifier: GPL-2.0-or-later

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cpumask.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-wake-nohz-cpu-state-rust.h>
#include <linux/sched/nohz.h>

#define WAKE_NOHZ_TEST_WORKERS 4
#define WAKE_NOHZ_TEST_ITERATIONS 200

struct wake_nohz_worker {
	int assigned_cpu;
	int target_cpu;
	atomic_t *errors;
	struct completion *started;
	struct completion *start;
	struct completion *done;
};

#if defined(CONFIG_RUST_SCHED_WAKE_NOHZ_CPU_STATE) && \
	defined(CONFIG_SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST)

#define WAKE_STAGE_ENTRY RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_ENTRY
#define WAKE_STAGE_OFFLINE_CHECK \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_OFFLINE_CHECK
#define WAKE_STAGE_OFFLINE_RETURN \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_OFFLINE_RETURN
#define WAKE_STAGE_FULL_CHECK RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_FULL_CHECK
#define WAKE_STAGE_FULL_LOCAL_CHECK \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_FULL_LOCAL_CHECK
#define WAKE_STAGE_FULL_STOPPED_CHECK \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_FULL_STOPPED_CHECK
#define WAKE_STAGE_FULL_KICK_SELECTED \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_FULL_KICK_SELECTED
#define WAKE_STAGE_FULL_KICK_DELIVERED \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_FULL_KICK_DELIVERED
#define WAKE_STAGE_FULL_NO_KICK \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_FULL_NO_KICK
#define WAKE_STAGE_FULL_RETURN RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_FULL_RETURN
#define WAKE_STAGE_IDLE_CURRENT_CHECK \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_IDLE_CURRENT_CHECK
#define WAKE_STAGE_IDLE_CURRENT_RETURN \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_IDLE_CURRENT_RETURN
#define WAKE_STAGE_IDLE_TASK_SELECTED \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_IDLE_TASK_SELECTED
#define WAKE_STAGE_RESCHED_PUBLISHED \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_RESCHED_PUBLISHED
#define WAKE_STAGE_IPI_SEND_SELECTED \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_IPI_SEND_SELECTED
#define WAKE_STAGE_IPI_SENT RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_IPI_SENT
#define WAKE_STAGE_TRACE_EMIT_SELECTED \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_TRACE_EMIT_SELECTED
#define WAKE_STAGE_TRACE_EMITTED \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_TRACE_EMITTED
#define WAKE_STAGE_FAILURE_FULL_KICK \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_FAILURE_FULL_KICK
#define WAKE_STAGE_FAILURE_IDLE_PUBLISH \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_STAGE_FAILURE_IDLE_PUBLISH

#define WAKE_FAILURE_FULL_KICK \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_FAILURE_BEFORE_FULL_KICK
#define WAKE_FAILURE_IDLE_PUBLISH \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_FAILURE_BEFORE_IDLE_PUBLISH

#define WAKE_OUTCOME_OFFLINE \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_OUTCOME_OFFLINE_RETURNED
#define WAKE_OUTCOME_FULL_KICKED \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_OUTCOME_FULL_KICKED
#define WAKE_OUTCOME_FULL_NO_KICK \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_OUTCOME_FULL_NO_KICK
#define WAKE_OUTCOME_IDLE_CURRENT \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_OUTCOME_IDLE_CURRENT_RETURNED
#define WAKE_OUTCOME_IDLE_IPI \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_OUTCOME_IDLE_IPI_SENT
#define WAKE_OUTCOME_IDLE_TRACE \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_OUTCOME_IDLE_TRACE_EMITTED
#define WAKE_OUTCOME_INJECTED \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_OUTCOME_INJECTED_FAILURE

#define WAKE_SCENARIO_OFFLINE \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_TEST_SCENARIO_OFFLINE
#define WAKE_SCENARIO_FULL_NOHZ \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_TEST_SCENARIO_FULL_NOHZ
#define WAKE_SCENARIO_TICK_STOPPED \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_TEST_SCENARIO_TICK_STOPPED
#define WAKE_SCENARIO_SET_REMOTE \
	RUST_SCHED_WAKE_NOHZ_CPU_STATE_TEST_SCENARIO_SET_REMOTE

#define WAKE_TEST_DECISIONS (WAKE_NOHZ_TEST_WORKERS * WAKE_NOHZ_TEST_ITERATIONS)

static void wake_nohz_expect_stage(struct kunit *test, unsigned int stage,
				   unsigned int expected)
{
	KUNIT_EXPECT_EQ(test, expected,
			rust_sched_wake_nohz_cpu_test_count(stage));
}

static unsigned int wake_nohz_test_run(int cpu, int current_cpu,
				       unsigned int scenario)
{
	return rust_sched_wake_nohz_cpu_test_run(cpu, current_cpu, scenario);
}

#endif

static void wake_nohz_worker_idle_until_stopped(void)
{
	while (!kthread_should_stop()) {
		set_current_state(TASK_IDLE);
		if (!kthread_should_stop())
			schedule();
	}
	__set_current_state(TASK_RUNNING);
}

static int wake_nohz_worker_thread(void *data)
{
	struct wake_nohz_worker *worker = data;
	unsigned int i;

	if (set_cpus_allowed_ptr(current, cpumask_of(worker->assigned_cpu)))
		atomic_inc(worker->errors);

	complete(worker->started);
	wait_for_completion(worker->start);

	for (i = 0; i < WAKE_NOHZ_TEST_ITERATIONS; i++) {
#if defined(CONFIG_RUST_SCHED_WAKE_NOHZ_CPU_STATE) && \
	defined(CONFIG_SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST)
		unsigned int scenario = WAKE_SCENARIO_FULL_NOHZ |
					WAKE_SCENARIO_TICK_STOPPED;
		unsigned int outcome;

		outcome = wake_nohz_test_run(worker->target_cpu,
					     worker->assigned_cpu, scenario);
		if (outcome != WAKE_OUTCOME_FULL_KICKED)
			atomic_inc(worker->errors);
#else
		wake_up_nohz_cpu(worker->assigned_cpu);
#endif
	}

	complete(worker->done);
	wake_nohz_worker_idle_until_stopped();
	return 0;
}

static void wake_nohz_test_production_roundtrip(struct kunit *test)
{
	int current_cpu;
	int target_cpu;
	int cpu;

	preempt_disable();
	current_cpu = smp_processor_id();
	target_cpu = current_cpu;

	for_each_online_cpu(cpu) {
		if (cpu != current_cpu) {
			target_cpu = cpu;
			break;
		}
	}

	wake_up_nohz_cpu(target_cpu);
	preempt_enable();
}

#if defined(CONFIG_RUST_SCHED_WAKE_NOHZ_CPU_STATE) && \
	defined(CONFIG_SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST)

static void wake_nohz_test_offline_suppresses_wake(struct kunit *test)
{
	unsigned int scenario =
		WAKE_SCENARIO_OFFLINE | WAKE_SCENARIO_FULL_NOHZ |
		WAKE_SCENARIO_TICK_STOPPED | WAKE_SCENARIO_SET_REMOTE;
	unsigned int outcome;

	rust_sched_wake_nohz_cpu_test_reset();
	outcome = wake_nohz_test_run(1, 0, scenario);
	KUNIT_EXPECT_EQ(test, WAKE_OUTCOME_OFFLINE, outcome);
	wake_nohz_expect_stage(test, WAKE_STAGE_ENTRY, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_OFFLINE_CHECK, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_OFFLINE_RETURN, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_CHECK, 0);
	wake_nohz_expect_stage(test, WAKE_STAGE_RESCHED_PUBLISHED, 0);
	KUNIT_EXPECT_EQ(test, 0, rust_sched_wake_nohz_cpu_test_failure_count());
}

static void wake_nohz_test_full_local_stopped_kicks(struct kunit *test)
{
	unsigned int scenario = WAKE_SCENARIO_FULL_NOHZ |
				WAKE_SCENARIO_TICK_STOPPED;
	unsigned int outcome;

	rust_sched_wake_nohz_cpu_test_reset();
	outcome = wake_nohz_test_run(1, 1, scenario);
	KUNIT_EXPECT_EQ(test, WAKE_OUTCOME_FULL_KICKED, outcome);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_LOCAL_CHECK, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_STOPPED_CHECK, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_KICK_SELECTED, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_KICK_DELIVERED, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_NO_KICK, 0);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_RETURN, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_RESCHED_PUBLISHED, 0);
}

static void wake_nohz_test_full_local_running_does_not_kick(struct kunit *test)
{
	unsigned int scenario = WAKE_SCENARIO_FULL_NOHZ;
	unsigned int outcome;

	rust_sched_wake_nohz_cpu_test_reset();
	outcome = wake_nohz_test_run(1, 1, scenario);
	KUNIT_EXPECT_EQ(test, WAKE_OUTCOME_FULL_NO_KICK, outcome);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_STOPPED_CHECK, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_KICK_SELECTED, 0);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_NO_KICK, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_RETURN, 1);
}

static void wake_nohz_test_full_remote_kicks(struct kunit *test)
{
	unsigned int scenario = WAKE_SCENARIO_FULL_NOHZ;
	unsigned int outcome;

	rust_sched_wake_nohz_cpu_test_reset();
	outcome = wake_nohz_test_run(1, 0, scenario);
	KUNIT_EXPECT_EQ(test, WAKE_OUTCOME_FULL_KICKED, outcome);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_LOCAL_CHECK, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_STOPPED_CHECK, 0);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_KICK_DELIVERED, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_RETURN, 1);
}

static void wake_nohz_test_idle_current_is_noop(struct kunit *test)
{
	unsigned int outcome;

	rust_sched_wake_nohz_cpu_test_reset();
	outcome = wake_nohz_test_run(1, 1, 0);
	KUNIT_EXPECT_EQ(test, WAKE_OUTCOME_IDLE_CURRENT, outcome);
	wake_nohz_expect_stage(test, WAKE_STAGE_IDLE_CURRENT_CHECK, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_IDLE_CURRENT_RETURN, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_IDLE_TASK_SELECTED, 0);
	wake_nohz_expect_stage(test, WAKE_STAGE_RESCHED_PUBLISHED, 0);
}

static void wake_nohz_test_idle_nonpolling_sends_ipi(struct kunit *test)
{
	unsigned int scenario = WAKE_SCENARIO_SET_REMOTE;
	unsigned int outcome;

	rust_sched_wake_nohz_cpu_test_reset();
	outcome = wake_nohz_test_run(1, 0, scenario);
	KUNIT_EXPECT_EQ(test, WAKE_OUTCOME_IDLE_IPI, outcome);
	wake_nohz_expect_stage(test, WAKE_STAGE_IDLE_TASK_SELECTED, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_RESCHED_PUBLISHED, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_IPI_SEND_SELECTED, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_IPI_SENT, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_TRACE_EMITTED, 0);
}

static void wake_nohz_test_idle_polling_emits_trace(struct kunit *test)
{
	unsigned int outcome;

	rust_sched_wake_nohz_cpu_test_reset();
	outcome = wake_nohz_test_run(1, 0, 0);
	KUNIT_EXPECT_EQ(test, WAKE_OUTCOME_IDLE_TRACE, outcome);
	wake_nohz_expect_stage(test, WAKE_STAGE_IDLE_TASK_SELECTED, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_RESCHED_PUBLISHED, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_TRACE_EMIT_SELECTED, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_TRACE_EMITTED, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_IPI_SENT, 0);
}

static void wake_nohz_test_injected_failure_recovery(struct kunit *test)
{
	unsigned int full_scenario = WAKE_SCENARIO_FULL_NOHZ;
	unsigned int idle_scenario = WAKE_SCENARIO_SET_REMOTE;
	unsigned int outcome;

	rust_sched_wake_nohz_cpu_test_reset();
	rust_sched_wake_nohz_cpu_test_fail_next(WAKE_FAILURE_FULL_KICK);
	outcome = wake_nohz_test_run(1, 0, full_scenario);
	KUNIT_EXPECT_EQ(test, WAKE_OUTCOME_INJECTED, outcome);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_wake_nohz_cpu_test_failure_count());
	wake_nohz_expect_stage(test, WAKE_STAGE_FAILURE_FULL_KICK, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_KICK_DELIVERED, 0);

	outcome = wake_nohz_test_run(1, 0, full_scenario);
	KUNIT_EXPECT_EQ(test, WAKE_OUTCOME_FULL_KICKED, outcome);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_wake_nohz_cpu_test_failure_count());
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_KICK_DELIVERED, 1);

	rust_sched_wake_nohz_cpu_test_fail_next(WAKE_FAILURE_IDLE_PUBLISH);
	outcome = wake_nohz_test_run(1, 0, idle_scenario);
	KUNIT_EXPECT_EQ(test, WAKE_OUTCOME_INJECTED, outcome);
	KUNIT_EXPECT_EQ(test, 2, rust_sched_wake_nohz_cpu_test_failure_count());
	wake_nohz_expect_stage(test, WAKE_STAGE_FAILURE_IDLE_PUBLISH, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_RESCHED_PUBLISHED, 0);

	outcome = wake_nohz_test_run(1, 0, idle_scenario);
	KUNIT_EXPECT_EQ(test, WAKE_OUTCOME_IDLE_IPI, outcome);
	KUNIT_EXPECT_EQ(test, 2, rust_sched_wake_nohz_cpu_test_failure_count());
	wake_nohz_expect_stage(test, WAKE_STAGE_RESCHED_PUBLISHED, 1);
	wake_nohz_expect_stage(test, WAKE_STAGE_IPI_SENT, 1);
}

#endif

static void wake_nohz_test_concurrent_four_workers(struct kunit *test)
{
	struct wake_nohz_worker workers[WAKE_NOHZ_TEST_WORKERS] = {};
	struct task_struct *tasks[WAKE_NOHZ_TEST_WORKERS] = {};
	struct completion started[WAKE_NOHZ_TEST_WORKERS];
	struct completion done[WAKE_NOHZ_TEST_WORKERS];
	struct completion start;
	int online_cpus[WAKE_NOHZ_TEST_WORKERS];
	atomic_t errors = ATOMIC_INIT(0);
	int online_count = 0;
	unsigned int i;
	int cpu;
	int started_workers = 0;

#if defined(CONFIG_RUST_SCHED_WAKE_NOHZ_CPU_STATE) && \
	defined(CONFIG_SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST)
	rust_sched_wake_nohz_cpu_test_reset();
#endif

	for_each_online_cpu(cpu) {
		if (online_count == WAKE_NOHZ_TEST_WORKERS)
			break;
		online_cpus[online_count++] = cpu;
	}

	init_completion(&start);
	for (i = 0; i < WAKE_NOHZ_TEST_WORKERS; i++) {
		int assigned_cpu = online_cpus[i % online_count];
		int target_cpu = online_cpus[(i + 1) % online_count];

		init_completion(&started[i]);
		init_completion(&done[i]);
		workers[i].assigned_cpu = assigned_cpu;
		workers[i].target_cpu = target_cpu;
		workers[i].errors = &errors;
		workers[i].started = &started[i];
		workers[i].start = &start;
		workers[i].done = &done[i];

		tasks[i] = kthread_run(wake_nohz_worker_thread, &workers[i],
				       "wake-nohz-%u", i);
		if (IS_ERR_OR_NULL(tasks[i])) {
			tasks[i] = NULL;
			break;
		}
		started_workers++;
	}

	if (started_workers != WAKE_NOHZ_TEST_WORKERS) {
		KUNIT_FAIL(test, "failed to start wake-nohz worker");
		complete_all(&start);
		goto cleanup;
	}

	for (i = 0; i < WAKE_NOHZ_TEST_WORKERS; i++)
		wait_for_completion(&started[i]);

	complete_all(&start);

	for (i = 0; i < WAKE_NOHZ_TEST_WORKERS; i++)
		wait_for_completion(&done[i]);

	KUNIT_EXPECT_EQ(test, 0, atomic_read(&errors));

#if defined(CONFIG_RUST_SCHED_WAKE_NOHZ_CPU_STATE) && \
	defined(CONFIG_SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST)
	wake_nohz_expect_stage(test, WAKE_STAGE_ENTRY, WAKE_TEST_DECISIONS);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_KICK_DELIVERED,
			       WAKE_TEST_DECISIONS);
	wake_nohz_expect_stage(test, WAKE_STAGE_FULL_RETURN,
			       WAKE_TEST_DECISIONS);
	KUNIT_EXPECT_EQ(test, 0, rust_sched_wake_nohz_cpu_test_failure_count());
#endif

cleanup:
	for (i = 0; i < started_workers; i++)
		kthread_stop(tasks[i]);
}

static struct kunit_case wake_nohz_test_cases[] = {
	KUNIT_CASE(wake_nohz_test_production_roundtrip),
#if defined(CONFIG_RUST_SCHED_WAKE_NOHZ_CPU_STATE) && \
	defined(CONFIG_SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST)
	KUNIT_CASE(wake_nohz_test_offline_suppresses_wake),
	KUNIT_CASE(wake_nohz_test_full_local_stopped_kicks),
	KUNIT_CASE(wake_nohz_test_full_local_running_does_not_kick),
	KUNIT_CASE(wake_nohz_test_full_remote_kicks),
	KUNIT_CASE(wake_nohz_test_idle_current_is_noop),
	KUNIT_CASE(wake_nohz_test_idle_nonpolling_sends_ipi),
	KUNIT_CASE(wake_nohz_test_idle_polling_emits_trace),
	KUNIT_CASE(wake_nohz_test_injected_failure_recovery),
#endif
	KUNIT_CASE(wake_nohz_test_concurrent_four_workers),
	{}
};

static struct kunit_suite wake_nohz_test_suite = {
	.name = "wake_nohz_cpu_state",
	.test_cases = wake_nohz_test_cases,
};

kunit_test_suite(wake_nohz_test_suite);

MODULE_DESCRIPTION("KUnit tests for scheduler NOHZ CPU wake state");
MODULE_LICENSE("GPL");
