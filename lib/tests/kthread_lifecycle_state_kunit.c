// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/kthread.h>
#include <linux/kthread-lifecycle-state-rust.h>
#include <linux/sched.h>
#include <linux/sched/task.h>
#include <linux/smp.h>

#define LIFECYCLE_WORKERS 4
#define LIFECYCLE_REPEATS 3
#define LIFECYCLE_FREE_RETRIES 100

struct kthread_lifecycle_worker {
	struct completion started;
	atomic_t loops;
	atomic_t parks;
	atomic_t resumes;
	atomic_t predicate_calls;
	atomic_t freezable_calls;
	atomic_t stop_seen;
};

static int kthread_lifecycle_worker_fn(void *data)
{
	struct kthread_lifecycle_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);

	for (;;) {
		atomic_inc(&worker->loops);
		if (kthread_should_stop()) {
			atomic_inc(&worker->stop_seen);
			return 0;
		}

		if (kthread_should_park()) {
			atomic_inc(&worker->parks);
			kthread_parkme();
			atomic_inc(&worker->resumes);
		} else if (kthread_should_stop_or_park()) {
			atomic_inc(&worker->predicate_calls);
		}

		if (kthread_freezable_should_stop(NULL)) {
			atomic_inc(&worker->stop_seen);
			return 0;
		}
		atomic_inc(&worker->freezable_calls);
		cond_resched();
	}
}

static void kthread_lifecycle_run_one(struct kunit *test, unsigned int cpu,
				      bool park, bool stop_put)
{
	struct kthread_lifecycle_worker worker;
	struct task_struct *task;
	int ret;

	init_completion(&worker.started);
	atomic_set(&worker.loops, 0);
	atomic_set(&worker.parks, 0);
	atomic_set(&worker.resumes, 0);
	atomic_set(&worker.predicate_calls, 0);
	atomic_set(&worker.freezable_calls, 0);
	atomic_set(&worker.stop_seen, 0);

	task = kthread_create_on_cpu(kthread_lifecycle_worker_fn, &worker, cpu,
				     "kthread-lifecycle-%u");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	kthread_set_per_cpu(task, cpu);
	KUNIT_ASSERT_TRUE(test, kthread_is_per_cpu(task));
	KUNIT_ASSERT_EQ(test, 1, wake_up_process(task));
	wait_for_completion(&worker.started);

	if (park) {
		KUNIT_ASSERT_EQ(test, 0, kthread_park(task));
		KUNIT_ASSERT_GE(test, atomic_read(&worker.parks), 1);
		kthread_unpark(task);
		msleep(20);
		KUNIT_ASSERT_GE(test, atomic_read(&worker.resumes), 1);
	}

	if (stop_put) {
		get_task_struct(task);
		ret = kthread_stop_put(task);
	} else {
		ret = kthread_stop(task);
	}
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_GT(test, atomic_read(&worker.loops), 0);
	KUNIT_EXPECT_GT(test, atomic_read(&worker.freezable_calls), 0);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&worker.stop_seen));
	msleep(20);
}

static void kthread_lifecycle_state_real_task(struct kunit *test)
{
	kthread_lifecycle_run_one(test, 0, true, false);
}

static void kthread_lifecycle_state_concurrent(struct kunit *test)
{
	struct kthread_lifecycle_worker workers[LIFECYCLE_WORKERS];
	struct task_struct *tasks[LIFECYCLE_WORKERS];
	struct kthread_lifecycle_worker *worker;
	struct task_struct *task;
	unsigned int online = num_online_cpus();
	int cpu;
	int index;

	for (index = 0; index < LIFECYCLE_WORKERS; index++) {
		init_completion(&workers[index].started);
		atomic_set(&workers[index].loops, 0);
		atomic_set(&workers[index].parks, 0);
		atomic_set(&workers[index].resumes, 0);
		atomic_set(&workers[index].predicate_calls, 0);
		atomic_set(&workers[index].freezable_calls, 0);
		atomic_set(&workers[index].stop_seen, 0);
		worker = &workers[index];
		cpu = index % online;
		task = kthread_create_on_cpu(kthread_lifecycle_worker_fn,
					     worker, cpu,
					     "kthread-lifecycle-%u");
		tasks[index] = task;
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
		kthread_set_per_cpu(task, cpu);
		KUNIT_ASSERT_TRUE(test, kthread_is_per_cpu(task));
	}

	for (index = 0; index < LIFECYCLE_WORKERS; index++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[index]));
	for (index = 0; index < LIFECYCLE_WORKERS; index++)
		wait_for_completion(&workers[index].started);

	for (index = 0; index < LIFECYCLE_WORKERS; index++)
		KUNIT_ASSERT_EQ(test, 0, kthread_park(tasks[index]));
	for (index = 0; index < LIFECYCLE_WORKERS; index++)
		kthread_unpark(tasks[index]);
	msleep(20);

	for (index = 0; index < LIFECYCLE_WORKERS; index++) {
		int ret;
		int freezable_calls;

		if (index & 1) {
			get_task_struct(tasks[index]);
			ret = kthread_stop_put(tasks[index]);
		} else {
			ret = kthread_stop(tasks[index]);
		}
		KUNIT_ASSERT_EQ(test, 0, ret);
		KUNIT_EXPECT_GE(test, atomic_read(&workers[index].parks), 1);
		KUNIT_EXPECT_GE(test, atomic_read(&workers[index].resumes), 1);
		KUNIT_EXPECT_GT(test, atomic_read(&workers[index].loops), 0);
		freezable_calls = atomic_read(&workers[index].freezable_calls);
		KUNIT_EXPECT_GT(test, freezable_calls, 0);
		KUNIT_EXPECT_EQ(test, 1,
				atomic_read(&workers[index].stop_seen));
	}
	msleep(20);
}

static void kthread_lifecycle_state_repeat(struct kunit *test)
{
	int round;

	for (round = 0; round < LIFECYCLE_REPEATS; round++)
		kthread_lifecycle_run_one(test, round % num_online_cpus(), true,
					  round & 1);
}

struct kthread_lifecycle_exit_worker {
	struct completion started;
	atomic_t freezable_checks;
	atomic_t stop_seen;
	int result;
};

static int kthread_lifecycle_exit_fn(void *data)
{
	struct kthread_lifecycle_exit_worker *worker = data;

	complete(&worker->started);
	while (!kthread_should_stop()) {
		bool frozen = true;

		atomic_inc(&worker->freezable_checks);
		kthread_freezable_should_stop(&frozen);
		cond_resched();
	}
	atomic_inc(&worker->stop_seen);
	return worker->result;
}

static void kthread_lifecycle_state_exit_and_freezer(struct kunit *test)
{
	struct kthread_lifecycle_exit_worker worker;
	struct task_struct *task;

	init_completion(&worker.started);
	atomic_set(&worker.freezable_checks, 0);
	atomic_set(&worker.stop_seen, 0);
	worker.result = -ERESTARTSYS;

	task = kthread_create(kthread_lifecycle_exit_fn, &worker,
			      "kthread-lifecycle-exit");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	KUNIT_ASSERT_EQ(test, 1, wake_up_process(task));
	wait_for_completion(&worker.started);
	msleep(20);
	KUNIT_ASSERT_EQ(test, worker.result, kthread_stop(task));
	KUNIT_EXPECT_GT(test, atomic_read(&worker.freezable_checks), 0);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&worker.stop_seen));

	init_completion(&worker.started);
	atomic_set(&worker.freezable_checks, 0);
	atomic_set(&worker.stop_seen, 0);
	task = kthread_create(kthread_lifecycle_exit_fn, &worker,
			      "kthread-lifecycle-unstarted");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	KUNIT_ASSERT_EQ(test, -EINTR, kthread_stop(task));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&worker.stop_seen));
	msleep(20);
}

#ifdef CONFIG_RUST_KTHREAD_LIFECYCLE_STATE
static u32 kthread_lifecycle_count(u32 entry, u32 stage)
{
	return rust_kthread_test_count(entry, stage);
}

static u32 kthread_lifecycle_complete_count(u32 entry)
{
	return kthread_lifecycle_count(entry, RUST_KTHREAD_TEST_STAGE_COMPLETE);
}

static void kthread_lifecycle_state_direct_entries(struct kunit *test)
{
	struct kthread_lifecycle_worker worker;
	struct task_struct *task;
	u32 entry;

	init_completion(&worker.started);
	atomic_set(&worker.loops, 0);
	atomic_set(&worker.parks, 0);
	atomic_set(&worker.resumes, 0);
	atomic_set(&worker.predicate_calls, 0);
	atomic_set(&worker.freezable_calls, 0);
	atomic_set(&worker.stop_seen, 0);

	rust_kthread_test_scope(false);
	rust_kthread_test_reset();
	rust_kthread_test_capture(true);

	task = kthread_create_on_cpu(kthread_lifecycle_worker_fn, &worker, 0,
				     "kthread-lifecycle-direct-%u");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	kthread_set_per_cpu(task, 0);
	KUNIT_ASSERT_TRUE(test, kthread_is_per_cpu(task));
	KUNIT_ASSERT_EQ(test, 1, wake_up_process(task));
	wait_for_completion(&worker.started);
	KUNIT_ASSERT_EQ(test, 0, kthread_park(task));
	kthread_unpark(task);
	msleep(20);
	get_task_struct(task);
	KUNIT_ASSERT_EQ(test, 0, kthread_stop_put(task));

	for (entry = RUST_KTHREAD_TEST_ENTRY_FREE_STRUCT;
	     entry == RUST_KTHREAD_TEST_ENTRY_FREE_STRUCT; entry++) {
		int retry;

		for (retry = 0; retry < LIFECYCLE_FREE_RETRIES; retry++) {
			if (kthread_lifecycle_complete_count(entry))
				break;
			usleep_range(2000, 3000);
		}
	}
	rust_kthread_test_capture(false);

	for (entry = RUST_KTHREAD_TEST_ENTRY_CREATE_NODE;
	     entry <= RUST_KTHREAD_TEST_ENTRY_COUNT; entry++) {
		KUNIT_EXPECT_GT_MSG(test,
				    kthread_lifecycle_complete_count(entry), 0,
				    "entry %u", entry);
	}
	KUNIT_EXPECT_EQ(test, 0, rust_kthread_test_failure_count());
}

static void kthread_lifecycle_state_create_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_CREATE_RESULT,
			rust_kthread_test_create_plan(false, false));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_CREATE_RESULT,
			rust_kthread_test_create_plan(false, true));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_CREATE_INTERRUPTED,
			rust_kthread_test_create_plan(true, true));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_CREATE_WAIT,
			rust_kthread_test_create_plan(true, false));
}

static void kthread_lifecycle_state_park_unpark_stop_plans(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_PARK_NOOP,
			rust_kthread_test_park_plan(true, false, true));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_PARK_NOOP,
			rust_kthread_test_park_plan(false, true, true));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_PARK_SELF,
			rust_kthread_test_park_plan(false, false, true));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_PARK_REMOTE,
			rust_kthread_test_park_plan(false, false, false));

	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_UNPARK_SKIP,
			rust_kthread_test_unpark_plan(false, false));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_UNPARK_SKIP,
			rust_kthread_test_unpark_plan(false, true));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_UNPARK_CLEAR,
			rust_kthread_test_unpark_plan(true, false));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_UNPARK_BIND,
			rust_kthread_test_unpark_plan(true, true));

	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_STOP_SKIP_UNPARK,
			rust_kthread_test_stop_plan(false));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_STOP_UNPARK,
			rust_kthread_test_stop_plan(true));
}

static void kthread_lifecycle_state_cpu_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_CPU_REJECT,
			rust_kthread_test_cpu_plan(false, false, 3));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_CPU_REJECT,
			rust_kthread_test_cpu_plan(false, true, -1));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_CPU_CLEAR,
			rust_kthread_test_cpu_plan(true, false, -1));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_CPU_CLEAR,
			rust_kthread_test_cpu_plan(true, true, -7));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_CPU_SET,
			rust_kthread_test_cpu_plan(true, false, 3));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_CPU_SET,
			rust_kthread_test_cpu_plan(true, true, 0));
}

static void kthread_lifecycle_state_exit_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_EXIT_SKIP,
			rust_kthread_test_exit_plan(false, false));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_EXIT_SKIP,
			rust_kthread_test_exit_plan(false, true));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_EXIT_UNLINK,
			rust_kthread_test_exit_plan(true, false));
	KUNIT_EXPECT_EQ(test, RUST_KTHREAD_TEST_EXIT_FREE,
			rust_kthread_test_exit_plan(true, true));
}

static void kthread_lifecycle_state_direct_rollback(struct kunit *test)
{
	struct task_struct *task;
	u32 count;

	rust_kthread_test_scope(true);

	rust_kthread_test_reset();
	rust_kthread_test_fail_next(RUST_KTHREAD_TEST_ENTRY_CREATE_NODE,
				    RUST_KTHREAD_TEST_STAGE_PROGRESS);
	rust_kthread_test_capture(true);
	task = __kthread_create_on_node(kthread_lifecycle_worker_fn, NULL, 0,
					NULL);
	rust_kthread_test_capture(false);
	KUNIT_EXPECT_TRUE(test, IS_ERR(task));
	KUNIT_EXPECT_EQ(test, 1, rust_kthread_test_failure_count());
	count = kthread_lifecycle_count(RUST_KTHREAD_TEST_ENTRY_CREATE_NODE,
					RUST_KTHREAD_TEST_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);

	rust_kthread_test_reset();
	rust_kthread_test_fail_next(RUST_KTHREAD_TEST_ENTRY_PARK,
				    RUST_KTHREAD_TEST_STAGE_PROGRESS);
	rust_kthread_test_capture(true);
	KUNIT_EXPECT_EQ(test, -EBUSY, kthread_park(NULL));
	rust_kthread_test_capture(false);
	count = kthread_lifecycle_count(RUST_KTHREAD_TEST_ENTRY_PARK,
					RUST_KTHREAD_TEST_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);

	rust_kthread_test_reset();
	rust_kthread_test_fail_next(RUST_KTHREAD_TEST_ENTRY_STOP_PUT,
				    RUST_KTHREAD_TEST_STAGE_ENTRY);
	rust_kthread_test_capture(true);
	KUNIT_EXPECT_EQ(test, -EINTR, kthread_stop_put(NULL));
	rust_kthread_test_capture(false);
	count = kthread_lifecycle_count(RUST_KTHREAD_TEST_ENTRY_STOP_PUT,
					RUST_KTHREAD_TEST_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);
}

static void kthread_lifecycle_state_failure_matrix(struct kunit *test)
{
	u32 entry;
	u32 stage;
	u32 recorded;
	u32 count;

	rust_kthread_test_scope(true);
	for (entry = RUST_KTHREAD_TEST_ENTRY_CREATE_NODE;
	     entry <= RUST_KTHREAD_TEST_ENTRY_COUNT; entry++) {
		for (stage = RUST_KTHREAD_TEST_STAGE_ENTRY;
		     stage <= RUST_KTHREAD_TEST_STAGE_PROGRESS; stage++) {
			rust_kthread_test_reset();
			KUNIT_EXPECT_TRUE(test,
					  rust_kthread_test_state_clear());
			rust_kthread_test_fail_next(entry, stage);
			KUNIT_EXPECT_FALSE(test,
					   rust_kthread_test_state_clear());
			rust_kthread_test_exercise(entry);

			KUNIT_EXPECT_EQ(test, 1,
					rust_kthread_test_failure_count());
			recorded = RUST_KTHREAD_TEST_STAGE_ENTRY;
			count = kthread_lifecycle_count(entry, recorded);
			KUNIT_EXPECT_GT(test, count, 0);
			recorded = RUST_KTHREAD_TEST_STAGE_ROLLBACK;
			count = kthread_lifecycle_count(entry, recorded);
			KUNIT_EXPECT_GT(test, count, 0);
			recorded = RUST_KTHREAD_TEST_STAGE_COMPLETE;
			count = kthread_lifecycle_count(entry, recorded);
			KUNIT_EXPECT_EQ(test, 0, count);
		}
	}
}

static void kthread_lifecycle_state_stage_order(struct kunit *test)
{
	u32 entry;
	u32 stage;
	u32 count;

	rust_kthread_test_scope(true);
	rust_kthread_test_reset();
	rust_kthread_test_observe_all();
	for (entry = RUST_KTHREAD_TEST_ENTRY_CREATE_NODE;
	     entry <= RUST_KTHREAD_TEST_ENTRY_COUNT; entry++) {
		count = kthread_lifecycle_count(entry,
						RUST_KTHREAD_TEST_STAGE_ENTRY);
		KUNIT_EXPECT_GT(test, count, 0);
		stage = RUST_KTHREAD_TEST_STAGE_PROGRESS;
		count = kthread_lifecycle_count(entry, stage);
		KUNIT_EXPECT_GT(test, count, 0);
		stage = RUST_KTHREAD_TEST_STAGE_COMPLETE;
		count = kthread_lifecycle_count(entry, stage);
		KUNIT_EXPECT_GT(test, count, 0);
		stage = RUST_KTHREAD_TEST_STAGE_ROLLBACK;
		count = kthread_lifecycle_count(entry, stage);
		KUNIT_EXPECT_EQ(test, 0, count);
	}
	KUNIT_EXPECT_EQ(test, 0, rust_kthread_test_failure_count());
}
#endif

static struct kunit_case kthread_lifecycle_state_cases[] = {
	KUNIT_CASE(kthread_lifecycle_state_real_task),
	KUNIT_CASE(kthread_lifecycle_state_concurrent),
	KUNIT_CASE(kthread_lifecycle_state_repeat),
	KUNIT_CASE(kthread_lifecycle_state_exit_and_freezer),
#ifdef CONFIG_RUST_KTHREAD_LIFECYCLE_STATE
	KUNIT_CASE(kthread_lifecycle_state_direct_entries),
	KUNIT_CASE(kthread_lifecycle_state_create_plan),
	KUNIT_CASE(kthread_lifecycle_state_park_unpark_stop_plans),
	KUNIT_CASE(kthread_lifecycle_state_cpu_plan),
	KUNIT_CASE(kthread_lifecycle_state_exit_plan),
	KUNIT_CASE(kthread_lifecycle_state_direct_rollback),
	KUNIT_CASE(kthread_lifecycle_state_failure_matrix),
	KUNIT_CASE(kthread_lifecycle_state_stage_order),
#endif
	{}
};

static struct kunit_suite kthread_lifecycle_state_suite = {
	.name = "kthread_lifecycle_state",
	.test_cases = kthread_lifecycle_state_cases,
};

kunit_test_suite(kthread_lifecycle_state_suite);
