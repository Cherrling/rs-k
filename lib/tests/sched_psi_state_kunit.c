// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/capability.h>
#include <linux/delay.h>
#include <linux/errno.h>
#include <linux/fs.h>
#include <linux/kernel.h>
#include <linux/kthread.h>
#include <linux/psi.h>
#include <linux/sched.h>
#include <linux/sched-psi-state-rust.h>

#define PSI_WORKERS 4
#define PSI_REPEATS 4

struct sched_psi_worker {
	struct completion started;
	atomic_t loops;
};

static int sched_psi_worker_fn(void *data)
{
	struct sched_psi_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		cond_resched();
		atomic_inc(&worker->loops);
	}

	return 0;
}

static void sched_psi_start_workers(struct kunit *test,
				    struct sched_psi_worker *workers,
				    struct task_struct **tasks, int count)
{
	int index;

	for (index = 0; index < count; index++) {
		init_completion(&workers[index].started);
		atomic_set(&workers[index].loops, 0);
		tasks[index] = kthread_create(sched_psi_worker_fn,
					      &workers[index],
					      "sched-psi-worker");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[index]);
	}
	for (index = 0; index < count; index++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[index]));
	for (index = 0; index < count; index++)
		wait_for_completion(&workers[index].started);
	msleep(100);
	for (index = 0; index < count; index++)
		KUNIT_ASSERT_EQ(test, 0, kthread_stop(tasks[index]));
	for (index = 0; index < count; index++)
		KUNIT_EXPECT_GT(test, atomic_read(&workers[index].loops), 0);
}

#ifdef CONFIG_RUST_SCHED_PSI_STATE
static u32 sched_psi_count(u32 entry, u32 stage)
{
	return rust_sched_psi_test_count(entry, stage);
}
#endif

static void sched_psi_real_task(struct kunit *test)
{
	struct sched_psi_worker worker;
	struct task_struct *task;

#ifdef CONFIG_RUST_SCHED_PSI_STATE
	rust_sched_psi_test_scope(false);
	rust_sched_psi_test_reset();
#endif
	sched_psi_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_PSI_STATE
	KUNIT_EXPECT_GT(test,
			sched_psi_count(RUST_SCHED_PSI_TEST_ENTRY_TASK_CHANGE,
					RUST_SCHED_PSI_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			sched_psi_count(RUST_SCHED_PSI_TEST_ENTRY_TASK_SWITCH,
					RUST_SCHED_PSI_TEST_STAGE_COMPLETE),
			0);
#ifdef CONFIG_IRQ_TIME_ACCOUNTING
	KUNIT_EXPECT_GT(test,
			sched_psi_count(RUST_SCHED_PSI_TEST_ENTRY_ACCOUNT_IRQ,
					RUST_SCHED_PSI_TEST_STAGE_COMPLETE),
			0);
#endif
	KUNIT_EXPECT_EQ(test, 0, rust_sched_psi_test_failure_count());
#endif
}

static void sched_psi_concurrent(struct kunit *test)
{
	struct sched_psi_worker workers[PSI_WORKERS];
	struct task_struct *tasks[PSI_WORKERS];

#ifdef CONFIG_RUST_SCHED_PSI_STATE
	rust_sched_psi_test_scope(false);
	rust_sched_psi_test_reset();
#endif
	sched_psi_start_workers(test, workers, tasks, ARRAY_SIZE(workers));
#ifdef CONFIG_RUST_SCHED_PSI_STATE
	KUNIT_EXPECT_GE(test,
			sched_psi_count(RUST_SCHED_PSI_TEST_ENTRY_TASK_CHANGE,
					RUST_SCHED_PSI_TEST_STAGE_COMPLETE),
			ARRAY_SIZE(workers));
	KUNIT_EXPECT_GE(test,
			sched_psi_count(RUST_SCHED_PSI_TEST_ENTRY_TASK_SWITCH,
					RUST_SCHED_PSI_TEST_STAGE_COMPLETE),
			ARRAY_SIZE(workers));
	KUNIT_EXPECT_EQ(test, 0, rust_sched_psi_test_failure_count());
#endif
}

static void sched_psi_repeat(struct kunit *test)
{
	struct sched_psi_worker worker;
	struct task_struct *task;
	int round;

#ifdef CONFIG_RUST_SCHED_PSI_STATE
	rust_sched_psi_test_scope(false);
	rust_sched_psi_test_reset();
#endif
	for (round = 0; round < PSI_REPEATS; round++)
		sched_psi_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_PSI_STATE
	KUNIT_EXPECT_GE(test,
			sched_psi_count(RUST_SCHED_PSI_TEST_ENTRY_TASK_CHANGE,
					RUST_SCHED_PSI_TEST_STAGE_COMPLETE),
			PSI_REPEATS);
	KUNIT_EXPECT_GE(test,
			sched_psi_count(RUST_SCHED_PSI_TEST_ENTRY_TASK_SWITCH,
					RUST_SCHED_PSI_TEST_STAGE_COMPLETE),
			PSI_REPEATS);
	KUNIT_EXPECT_EQ(test, 0, rust_sched_psi_test_failure_count());
#endif
}

static void sched_psi_memstall_cycle(struct kunit *test)
{
	unsigned long flags = 0;

#ifdef CONFIG_RUST_SCHED_PSI_STATE
	rust_sched_psi_test_scope(true);
	rust_sched_psi_test_reset();
	rust_sched_psi_test_capture(true);
#endif
	psi_memstall_enter(&flags);
	psi_memstall_leave(&flags);
#ifdef CONFIG_RUST_SCHED_PSI_STATE
	rust_sched_psi_test_capture(false);
	KUNIT_EXPECT_EQ(
		test, 1,
		sched_psi_count(RUST_SCHED_PSI_TEST_ENTRY_MEMSTALL_ENTER,
				RUST_SCHED_PSI_TEST_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(
		test, 1,
		sched_psi_count(RUST_SCHED_PSI_TEST_ENTRY_MEMSTALL_LEAVE,
				RUST_SCHED_PSI_TEST_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test, 0, rust_sched_psi_test_failure_count());
	KUNIT_EXPECT_TRUE(test, rust_sched_psi_test_state_clear());
	rust_sched_psi_test_scope(false);
#endif
}

#ifdef CONFIG_RUST_SCHED_PSI_STATE
static void sched_psi_trigger_lifecycle(struct kunit *test)
{
	char buffer[] = "some 100 2000000";
	struct file file = {};
	struct psi_trigger *trigger;
	struct psi_group *group = &psi_system;
	void *trigger_ptr;
	__poll_t poll;
	bool privileged;
	bool need_worker = false;

	file.f_cred = current_cred();
	privileged = cap_raised(file.f_cred->cap_effective, CAP_SYS_RESOURCE);

	rust_sched_psi_test_scope(true);
	rust_sched_psi_test_reset();
	rust_sched_psi_test_capture(true);
	trigger = psi_trigger_create(group, buffer, PSI_IO, &file, NULL,
				     &need_worker);
	KUNIT_ASSERT_FALSE(test, IS_ERR(trigger));
	KUNIT_EXPECT_EQ(test, privileged, need_worker);

	if (privileged) {
		KUNIT_ASSERT_EQ(test, 0,
				psi_trigger_create_rtpoll_worker(group));
		KUNIT_EXPECT_EQ(test, PSI_POLL, trigger->aggregator);
	} else {
		KUNIT_EXPECT_EQ(test, PSI_AVGS, trigger->aggregator);
	}

	trigger_ptr = trigger;
	WRITE_ONCE(trigger->event, 1);
	poll = psi_trigger_poll(&trigger_ptr, &file, NULL);
	KUNIT_EXPECT_TRUE(test, poll & EPOLLPRI);
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(trigger->event));

	psi_trigger_destroy(trigger);
	rust_sched_psi_test_capture(false);
	KUNIT_EXPECT_EQ(
		test, 1,
		sched_psi_count(RUST_SCHED_PSI_TEST_ENTRY_TRIGGER_CREATE,
				RUST_SCHED_PSI_TEST_STAGE_COMPLETE));
	if (privileged) {
		KUNIT_EXPECT_EQ(
			test, 1,
			sched_psi_count(RUST_SCHED_PSI_TEST_ENTRY_TRIGGER_WORKER,
					RUST_SCHED_PSI_TEST_STAGE_COMPLETE));
	}
	KUNIT_EXPECT_EQ(test, 1,
			sched_psi_count(RUST_SCHED_PSI_TEST_ENTRY_TRIGGER_POLL,
					RUST_SCHED_PSI_TEST_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(
		test, 1,
		sched_psi_count(RUST_SCHED_PSI_TEST_ENTRY_TRIGGER_DESTROY,
				RUST_SCHED_PSI_TEST_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test, 0, group->rtpoll_states);
	KUNIT_EXPECT_TRUE(test, list_empty(&group->rtpoll_triggers));
	KUNIT_EXPECT_TRUE(test, list_empty(&group->avg_triggers));
	KUNIT_EXPECT_EQ(test, 0, rust_sched_psi_test_failure_count());
	rust_sched_psi_test_scope(false);
}

static const u32 sched_psi_entries[] = {
	RUST_SCHED_PSI_TEST_ENTRY_INIT,
	RUST_SCHED_PSI_TEST_ENTRY_TASK_CHANGE,
	RUST_SCHED_PSI_TEST_ENTRY_TASK_SWITCH,
#ifdef CONFIG_IRQ_TIME_ACCOUNTING
	RUST_SCHED_PSI_TEST_ENTRY_ACCOUNT_IRQ,
#endif
	RUST_SCHED_PSI_TEST_ENTRY_MEMSTALL_ENTER,
	RUST_SCHED_PSI_TEST_ENTRY_MEMSTALL_LEAVE,
#ifdef CONFIG_CGROUPS
	RUST_SCHED_PSI_TEST_ENTRY_CGROUP_ALLOC,
	RUST_SCHED_PSI_TEST_ENTRY_CGROUP_FREE,
	RUST_SCHED_PSI_TEST_ENTRY_CGROUP_MOVE,
	RUST_SCHED_PSI_TEST_ENTRY_CGROUP_RESTART,
#endif
	RUST_SCHED_PSI_TEST_ENTRY_SHOW,
	RUST_SCHED_PSI_TEST_ENTRY_TRIGGER_WORKER,
	RUST_SCHED_PSI_TEST_ENTRY_TRIGGER_CREATE,
	RUST_SCHED_PSI_TEST_ENTRY_TRIGGER_DESTROY,
	RUST_SCHED_PSI_TEST_ENTRY_TRIGGER_POLL,
};

static void sched_psi_failure_matrix(struct kunit *test)
{
	u32 entry;
	u32 stage;
	u32 count;
	int index;

	rust_sched_psi_test_scope(true);
	for (index = 0; index < ARRAY_SIZE(sched_psi_entries); index++) {
		entry = sched_psi_entries[index];
		for (stage = RUST_SCHED_PSI_TEST_STAGE_ENTRY;
		     stage <= RUST_SCHED_PSI_TEST_STAGE_PROGRESS; stage++) {
			rust_sched_psi_test_reset();
			KUNIT_EXPECT_TRUE(test,
					  rust_sched_psi_test_state_clear());
			rust_sched_psi_test_fail_next(entry, stage);
			KUNIT_EXPECT_FALSE(test,
					   rust_sched_psi_test_state_clear());
			rust_sched_psi_test_exercise(entry);

			KUNIT_EXPECT_EQ(test, 1,
					rust_sched_psi_test_failure_count());
			count = sched_psi_count(
				entry, RUST_SCHED_PSI_TEST_STAGE_ENTRY);
			KUNIT_EXPECT_EQ(test, 1, count);
			count = sched_psi_count(
				entry, RUST_SCHED_PSI_TEST_STAGE_ROLLBACK);
			KUNIT_EXPECT_EQ(test, 1, count);
			count = sched_psi_count(
				entry, RUST_SCHED_PSI_TEST_STAGE_COMPLETE);
			KUNIT_EXPECT_EQ(test, 0, count);
			if (stage == RUST_SCHED_PSI_TEST_STAGE_PROGRESS) {
				count = sched_psi_count(
					entry,
					RUST_SCHED_PSI_TEST_STAGE_PROGRESS);
				KUNIT_EXPECT_EQ(test, 1, count);
			}
		}
	}
	rust_sched_psi_test_reset();
	KUNIT_EXPECT_TRUE(test, rust_sched_psi_test_state_clear());
	rust_sched_psi_test_scope(false);
}

static void sched_psi_stage_order(struct kunit *test)
{
	u32 entry;
	u32 count;

	rust_sched_psi_test_scope(true);
	rust_sched_psi_test_reset();
	rust_sched_psi_test_observe_all();
	for (entry = RUST_SCHED_PSI_TEST_ENTRY_INIT;
	     entry <= RUST_SCHED_PSI_TEST_ENTRY_COUNT; entry++) {
		count = sched_psi_count(entry, RUST_SCHED_PSI_TEST_STAGE_ENTRY);
		KUNIT_EXPECT_EQ_MSG(test, 1, count, "entry %u stage entry",
				    entry);
		count = sched_psi_count(entry,
					RUST_SCHED_PSI_TEST_STAGE_PROGRESS);
		KUNIT_EXPECT_EQ_MSG(test, 1, count, "entry %u stage progress",
				    entry);
		count = sched_psi_count(entry,
					RUST_SCHED_PSI_TEST_STAGE_COMPLETE);
		KUNIT_EXPECT_EQ_MSG(test, 1, count, "entry %u stage complete",
				    entry);
		count = sched_psi_count(entry,
					RUST_SCHED_PSI_TEST_STAGE_ROLLBACK);
		KUNIT_EXPECT_EQ_MSG(test, 0, count, "entry %u stage rollback",
				    entry);
	}
	KUNIT_EXPECT_EQ(test, 0, rust_sched_psi_test_failure_count());
	KUNIT_EXPECT_TRUE(test, rust_sched_psi_test_state_clear());
	rust_sched_psi_test_scope(false);
}

static void sched_psi_state_classification(struct kunit *test)
{
	u32 states;

	states = rust_sched_psi_test_states(0, 0, 0, 0, 0);
	KUNIT_EXPECT_EQ(test, 0U, states);

	states = rust_sched_psi_test_states(1, 0, 0, 0, 0);
	KUNIT_EXPECT_EQ(test,
			BIT(RUST_SCHED_PSI_STATE_IO_SOME) |
				BIT(RUST_SCHED_PSI_STATE_IO_FULL) |
				BIT(RUST_SCHED_PSI_STATE_NONIDLE),
			states);

	states = rust_sched_psi_test_states(1, 0, 2, 0, 0);
	KUNIT_EXPECT_EQ(test,
			BIT(RUST_SCHED_PSI_STATE_IO_SOME) |
				BIT(RUST_SCHED_PSI_STATE_CPU_SOME) |
				BIT(RUST_SCHED_PSI_STATE_CPU_FULL) |
				BIT(RUST_SCHED_PSI_STATE_NONIDLE),
			states);

	states = rust_sched_psi_test_states(1, 0, 1, 0, PSI_ONCPU);
	KUNIT_EXPECT_EQ(test,
			BIT(RUST_SCHED_PSI_STATE_IO_SOME) |
				BIT(RUST_SCHED_PSI_STATE_NONIDLE) | PSI_ONCPU,
			states);

	states = rust_sched_psi_test_states(0, 1, 1, 1, PSI_ONCPU);
	KUNIT_EXPECT_EQ(test,
			BIT(RUST_SCHED_PSI_STATE_MEM_SOME) |
				BIT(RUST_SCHED_PSI_STATE_MEM_FULL) |
				BIT(RUST_SCHED_PSI_STATE_NONIDLE) | PSI_ONCPU,
			states);

	states = rust_sched_psi_test_states(0, 1, 2, 1, PSI_ONCPU);
	KUNIT_EXPECT_EQ(test,
			BIT(RUST_SCHED_PSI_STATE_MEM_SOME) |
				BIT(RUST_SCHED_PSI_STATE_CPU_SOME) |
				BIT(RUST_SCHED_PSI_STATE_NONIDLE) | PSI_ONCPU,
			states);

	states = rust_sched_psi_test_states(0, 0, 1, 0, 0);
	KUNIT_EXPECT_EQ(test,
			BIT(RUST_SCHED_PSI_STATE_CPU_SOME) |
				BIT(RUST_SCHED_PSI_STATE_CPU_FULL) |
				BIT(RUST_SCHED_PSI_STATE_NONIDLE),
			states);
}

static void sched_psi_window_update(struct kunit *test)
{
	struct psi_window window;
	u64 growth;

	window = (struct psi_window){
		.size = 1000,
		.start_time = 100,
		.start_value = 50,
		.prev_growth = 20,
	};
	growth = rust_sched_psi_test_window_update(&window, 200, 100);
	KUNIT_EXPECT_EQ(test, 68ULL, growth);
	KUNIT_EXPECT_EQ(test, 100ULL, window.start_time);
	KUNIT_EXPECT_EQ(test, 50ULL, window.start_value);
	KUNIT_EXPECT_EQ(test, 20ULL, window.prev_growth);

	window = (struct psi_window){
		.size = 1000,
		.start_time = 100,
		.start_value = 50,
		.prev_growth = 20,
	};
	growth = rust_sched_psi_test_window_update(&window, 1200, 100);
	KUNIT_EXPECT_EQ(test, 50ULL, growth);
	KUNIT_EXPECT_EQ(test, 1200ULL, window.start_time);
	KUNIT_EXPECT_EQ(test, 100ULL, window.start_value);
	KUNIT_EXPECT_EQ(test, 50ULL, window.prev_growth);

	growth = rust_sched_psi_test_window_update(&window, 1500, 140);
	KUNIT_EXPECT_EQ(test, 75ULL, growth);

	window = (struct psi_window){
		.size = 1000,
		.start_time = 100,
		.start_value = 50,
		.prev_growth = 100,
	};
	growth = rust_sched_psi_test_window_update(&window, 1100, 150);
	KUNIT_EXPECT_EQ(test, 100ULL, growth);
	KUNIT_EXPECT_EQ(test, 100ULL, window.start_time);
	KUNIT_EXPECT_EQ(test, 50ULL, window.start_value);
	KUNIT_EXPECT_EQ(test, 100ULL, window.prev_growth);
}

static void sched_psi_average_calculation(struct kunit *test)
{
	unsigned long avg[3];

	avg[0] = 0;
	avg[1] = 0;
	avg[2] = 0;
	rust_sched_psi_test_calc_avgs(avg, 0, 1000, 1000);
	KUNIT_EXPECT_EQ(test, 37100UL, avg[0]);
	KUNIT_EXPECT_EQ(test, 6700UL, avg[1]);
	KUNIT_EXPECT_EQ(test, 1400UL, avg[2]);

	avg[0] = 1024;
	avg[1] = 1024;
	avg[2] = 1024;
	rust_sched_psi_test_calc_avgs(avg, 0, 1000, 1000);
	KUNIT_EXPECT_EQ(test, 37939UL, avg[0]);
	KUNIT_EXPECT_EQ(test, 7691UL, avg[1]);
	KUNIT_EXPECT_EQ(test, 2417UL, avg[2]);

	avg[0] = 0;
	avg[1] = 0;
	avg[2] = 0;
	rust_sched_psi_test_calc_avgs(avg, 0, 500, 1000);
	KUNIT_EXPECT_EQ(test, 18550UL, avg[0]);
	KUNIT_EXPECT_EQ(test, 3350UL, avg[1]);
	KUNIT_EXPECT_EQ(test, 700UL, avg[2]);

	avg[0] = 100;
	avg[1] = 100;
	avg[2] = 100;
	rust_sched_psi_test_calc_avgs(avg, 1, 0, 100);
	KUNIT_EXPECT_EQ(test, 66UL, avg[0]);
	KUNIT_EXPECT_EQ(test, 92UL, avg[1]);
	KUNIT_EXPECT_EQ(test, 98UL, avg[2]);

	avg[0] = 100;
	avg[1] = 100;
	avg[2] = 100;
	rust_sched_psi_test_calc_avgs(avg, 2, 0, 100);
	KUNIT_EXPECT_EQ(test, 54UL, avg[0]);
	KUNIT_EXPECT_EQ(test, 89UL, avg[1]);
	KUNIT_EXPECT_EQ(test, 97UL, avg[2]);
}

static void sched_psi_average_plan(struct kunit *test)
{
	struct rust_sched_psi_test_average_plan plan;

	rust_sched_psi_test_average_plan(1000, 0, 500, 100, &plan);
	KUNIT_EXPECT_EQ(test, 1100ULL, plan.next_update);
	KUNIT_EXPECT_EQ(test, 500ULL, plan.period);
	KUNIT_EXPECT_EQ(test, 5UL, plan.missed_periods);

	rust_sched_psi_test_average_plan(1000, 100, 900, 100, &plan);
	KUNIT_EXPECT_EQ(test, 1100ULL, plan.next_update);
	KUNIT_EXPECT_EQ(test, 800ULL, plan.period);
	KUNIT_EXPECT_EQ(test, 1UL, plan.missed_periods);

	rust_sched_psi_test_average_plan(900, 0, 500, 100, &plan);
	KUNIT_EXPECT_EQ(test, 1000ULL, plan.next_update);
	KUNIT_EXPECT_EQ(test, 500ULL, plan.period);
	KUNIT_EXPECT_EQ(test, 4UL, plan.missed_periods);

	rust_sched_psi_test_average_plan(500, 0, 500, 100, &plan);
	KUNIT_EXPECT_EQ(test, 600ULL, plan.next_update);
	KUNIT_EXPECT_EQ(test, 500ULL, plan.period);
	KUNIT_EXPECT_EQ(test, 0UL, plan.missed_periods);
}

static void sched_psi_trigger_plan(struct kunit *test)
{
	enum psi_states state = UINT_MAX;
	enum psi_aggregators aggregator = UINT_MAX;
	int ret;

	ret = rust_sched_psi_test_trigger_plan(PSI_IO, true, false, 100,
					       2000000, &state, &aggregator);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, PSI_IO_SOME, state);
	KUNIT_EXPECT_EQ(test, PSI_POLL, aggregator);

	ret = rust_sched_psi_test_trigger_plan(PSI_MEM, false, true, 2000000,
					       4000000, &state, &aggregator);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, PSI_MEM_FULL, state);
	KUNIT_EXPECT_EQ(test, PSI_AVGS, aggregator);

	ret = rust_sched_psi_test_trigger_plan(PSI_CPU, false, false, 1,
					       2000000, &state, &aggregator);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, PSI_CPU_SOME, state);
	KUNIT_EXPECT_EQ(test, PSI_AVGS, aggregator);

#ifdef CONFIG_IRQ_TIME_ACCOUNTING
	ret = rust_sched_psi_test_trigger_plan(PSI_IRQ, true, true, 10, 2000000,
					       &state, &aggregator);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, PSI_IRQ_FULL, state);
	KUNIT_EXPECT_EQ(test, PSI_POLL, aggregator);

	state = UINT_MAX;
	aggregator = UINT_MAX;
	ret = rust_sched_psi_test_trigger_plan(PSI_IRQ, true, false, 10,
					       2000000, &state, &aggregator);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	KUNIT_EXPECT_EQ(test, UINT_MAX, state);
	KUNIT_EXPECT_EQ(test, UINT_MAX, aggregator);
#endif

	state = UINT_MAX;
	aggregator = UINT_MAX;
	KUNIT_EXPECT_EQ(test, -EINVAL,
			rust_sched_psi_test_trigger_plan(PSI_IO, true, false,
							 100, 0, &state,
							 &aggregator));
	KUNIT_EXPECT_EQ(test, UINT_MAX, state);
	KUNIT_EXPECT_EQ(test, UINT_MAX, aggregator);

	KUNIT_EXPECT_EQ(test, -EINVAL,
			rust_sched_psi_test_trigger_plan(
				PSI_IO, true, false, 100,
				RUST_SCHED_PSI_WINDOW_MAX_US + 1, &state,
				&aggregator));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			rust_sched_psi_test_trigger_plan(PSI_MEM, true, true, 0,
							 2000000, &state,
							 &aggregator));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			rust_sched_psi_test_trigger_plan(PSI_CPU, true, false,
							 2000001, 2000000,
							 &state, &aggregator));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			rust_sched_psi_test_trigger_plan(PSI_IO, false, false,
							 100, 1000000, &state,
							 &aggregator));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			rust_sched_psi_test_trigger_plan(NR_PSI_RESOURCES, true,
							 false, 100, 2000000,
							 &state, &aggregator));
}
#endif

static struct kunit_case sched_psi_cases[] = {
	KUNIT_CASE(sched_psi_real_task),
	KUNIT_CASE(sched_psi_concurrent),
	KUNIT_CASE(sched_psi_repeat),
	KUNIT_CASE(sched_psi_memstall_cycle),
#ifdef CONFIG_RUST_SCHED_PSI_STATE
	KUNIT_CASE(sched_psi_trigger_lifecycle),
	KUNIT_CASE(sched_psi_failure_matrix),
	KUNIT_CASE(sched_psi_stage_order),
	KUNIT_CASE(sched_psi_state_classification),
	KUNIT_CASE(sched_psi_window_update),
	KUNIT_CASE(sched_psi_average_calculation),
	KUNIT_CASE(sched_psi_average_plan),
	KUNIT_CASE(sched_psi_trigger_plan),
#endif
	{}
};

static struct kunit_suite sched_psi_suite = {
	.name = "sched_psi_state",
	.test_cases = sched_psi_cases,
};

kunit_test_suite(sched_psi_suite);
