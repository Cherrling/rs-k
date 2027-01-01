// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/err.h>
#include <linux/kthread.h>
#include <linux/rcupdate.h>
#include <linux/smp.h>
#include <linux/string.h>
#include <linux/workqueue.h>

#include <linux/workqueue-rcu-work-rust.h>

#define RCU_WORK_TEST_WORKERS 4
#define RCU_WORK_TEST_ITERATIONS 8
#define RCU_WORK_TEST_TIMEOUT (30 * HZ)

struct rcu_work_test_context {
	struct rcu_work rwork;
	struct completion done;
	atomic_t runs;
};

static void rcu_work_test_workfn(struct work_struct *work);

static void rcu_work_test_init(struct rcu_work_test_context *context)
{
	memset(context, 0, sizeof(*context));
	init_completion(&context->done);
	atomic_set(&context->runs, 0);
	INIT_RCU_WORK(&context->rwork, rcu_work_test_workfn);
}

static void rcu_work_test_workfn(struct work_struct *work)
{
	struct rcu_work_test_context *context =
		container_of(work, struct rcu_work_test_context, rwork.work);

	atomic_inc(&context->runs);
	complete(&context->done);
}

static void rcu_work_test_public_lifecycle(struct kunit *test)
{
	struct rcu_work_test_context context;

	rcu_work_test_init(&context);
	KUNIT_ASSERT_TRUE(test, queue_rcu_work(system_dfl_wq, &context.rwork));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&context.done, RCU_WORK_TEST_TIMEOUT));
	flush_rcu_work(&context.rwork);
	KUNIT_EXPECT_FALSE(test, flush_rcu_work(&context.rwork));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.runs));
	KUNIT_EXPECT_FALSE(test, work_pending(&context.rwork.work));
}

#ifdef CONFIG_RUST_RCU_WORK_STATE

static bool rcu_work_test_wait_stage(unsigned int stage, unsigned int minimum)
{
	unsigned int index;

	for (index = 0; index < 1000; index++) {
		if (rust_rcu_work_test_count(stage) >= minimum)
			return true;
		usleep_range(1000, 2000);
	}
	return false;
}

static void rcu_work_test_duplicate_pending_state(struct kunit *test)
{
	struct rcu_work_test_context context;

	rust_rcu_work_test_reset();
	rcu_work_test_init(&context);

	rcu_read_lock();
	KUNIT_ASSERT_TRUE(test, queue_rcu_work(system_dfl_wq, &context.rwork));
	KUNIT_EXPECT_FALSE(test, queue_rcu_work(system_dfl_wq, &context.rwork));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_rcu_work_test_count(
				RUST_RCU_WORK_STATE_STAGE_QUEUE_DUPLICATE));
	rcu_read_unlock();

	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&context.done, RCU_WORK_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_rcu_work_test_count(
				RUST_RCU_WORK_STATE_STAGE_QUEUE_PUBLISHED));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_rcu_work_test_count(
				RUST_RCU_WORK_STATE_STAGE_CALLBACK_QUEUED));
	flush_rcu_work(&context.rwork);
	KUNIT_EXPECT_FALSE(test, flush_rcu_work(&context.rwork));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.runs));
}

struct rcu_work_test_blocker {
	struct work_struct work;
	struct completion started;
	struct completion release;
};

static void rcu_work_test_blocker_fn(struct work_struct *work)
{
	struct rcu_work_test_blocker *blocker =
		container_of(work, struct rcu_work_test_blocker, work);

	complete(&blocker->started);
	wait_for_completion(&blocker->release);
}

struct rcu_work_test_flush_call {
	struct rcu_work_test_context *context;
	struct completion done;
	bool ret;
};

static int rcu_work_test_flush_thread(void *data)
{
	struct rcu_work_test_flush_call *call = data;

	call->ret = flush_rcu_work(&call->context->rwork);
	complete(&call->done);
	return 0;
}

static void rcu_work_test_pending_flush_state(struct kunit *test)
{
	struct workqueue_struct *wq;
	struct rcu_work_test_blocker blocker;
	struct rcu_work_test_context context;
	struct rcu_work_test_flush_call call;
	struct task_struct *task;

	wq = alloc_ordered_workqueue("rcu-work-test-pending", 0);
	KUNIT_ASSERT_NOT_NULL(test, wq);

	memset(&blocker, 0, sizeof(blocker));
	init_completion(&blocker.started);
	init_completion(&blocker.release);
	INIT_WORK(&blocker.work, rcu_work_test_blocker_fn);
	KUNIT_ASSERT_TRUE(test, queue_work(wq, &blocker.work));
	KUNIT_ASSERT_TRUE(test,
			  wait_for_completion_timeout(&blocker.started,
						      RCU_WORK_TEST_TIMEOUT));

	rust_rcu_work_test_reset();
	rcu_work_test_init(&context);
	KUNIT_ASSERT_TRUE(test, queue_rcu_work(wq, &context.rwork));

	memset(&call, 0, sizeof(call));
	call.context = &context;
	init_completion(&call.done);
	task = kthread_run(rcu_work_test_flush_thread, &call,
			   "rcu-work-test-flush");
	KUNIT_ASSERT_FALSE(test, IS_ERR(task));

	KUNIT_EXPECT_TRUE(test,
			  rcu_work_test_wait_stage(
				  RUST_RCU_WORK_STATE_STAGE_FLUSH_PENDING, 1));
	complete(&blocker.release);

	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&context.done, RCU_WORK_TEST_TIMEOUT));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&call.done, RCU_WORK_TEST_TIMEOUT));
	KUNIT_EXPECT_TRUE(test, call.ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.runs));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_rcu_work_test_count(
				RUST_RCU_WORK_STATE_STAGE_FLUSH_PENDING));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_rcu_work_test_count(
				RUST_RCU_WORK_STATE_STAGE_FLUSH_BARRIER));
	KUNIT_EXPECT_FALSE(test, flush_rcu_work(&context.rwork));

	kthread_stop(task);
	destroy_workqueue(wq);
}

static void rcu_work_test_failure_rollback(struct kunit *test)
{
	struct rcu_work_test_context context;
	struct workqueue_struct *wq;
	struct rcu_work_test_blocker blocker;

	rust_rcu_work_test_reset();
	rcu_work_test_init(&context);
	rust_rcu_work_test_fail_next(RUST_RCU_WORK_STATE_FAIL_QUEUE_ENTRY);
	KUNIT_EXPECT_FALSE(test, queue_rcu_work(system_dfl_wq, &context.rwork));
	KUNIT_EXPECT_EQ(test, 1U, rust_rcu_work_test_failure_count());
	KUNIT_EXPECT_FALSE(test, work_pending(&context.rwork.work));
	KUNIT_ASSERT_TRUE(test, queue_rcu_work(system_dfl_wq, &context.rwork));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&context.done, RCU_WORK_TEST_TIMEOUT));
	flush_rcu_work(&context.rwork);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.runs));

	rust_rcu_work_test_reset();
	rcu_work_test_init(&context);
	rust_rcu_work_test_fail_next(RUST_RCU_WORK_STATE_FAIL_QUEUE_CLAIMED);
	KUNIT_EXPECT_FALSE(test, queue_rcu_work(system_dfl_wq, &context.rwork));
	KUNIT_EXPECT_EQ(test, 1U, rust_rcu_work_test_failure_count());
	KUNIT_EXPECT_FALSE(test, work_pending(&context.rwork.work));
	KUNIT_ASSERT_TRUE(test, queue_rcu_work(system_dfl_wq, &context.rwork));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&context.done, RCU_WORK_TEST_TIMEOUT));
	flush_rcu_work(&context.rwork);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.runs));

	rust_rcu_work_test_reset();
	wq = alloc_ordered_workqueue("rcu-work-test-failure", 0);
	KUNIT_ASSERT_NOT_NULL(test, wq);
	memset(&blocker, 0, sizeof(blocker));
	init_completion(&blocker.started);
	init_completion(&blocker.release);
	INIT_WORK(&blocker.work, rcu_work_test_blocker_fn);
	KUNIT_ASSERT_TRUE(test, queue_work(wq, &blocker.work));
	KUNIT_ASSERT_TRUE(test,
			  wait_for_completion_timeout(&blocker.started,
						      RCU_WORK_TEST_TIMEOUT));
	rcu_work_test_init(&context);
	KUNIT_ASSERT_TRUE(test, queue_rcu_work(wq, &context.rwork));
	rust_rcu_work_test_fail_next(RUST_RCU_WORK_STATE_FAIL_FLUSH_WAIT);
	KUNIT_EXPECT_FALSE(test, flush_rcu_work(&context.rwork));
	KUNIT_EXPECT_EQ(test, 1U, rust_rcu_work_test_failure_count());
	KUNIT_EXPECT_TRUE(test, work_pending(&context.rwork.work));

	complete(&blocker.release);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&context.done, RCU_WORK_TEST_TIMEOUT));
	flush_rcu_work(&context.rwork);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.runs));
	KUNIT_EXPECT_FALSE(test, flush_rcu_work(&context.rwork));
	destroy_workqueue(wq);
}

static void rcu_work_test_reuse_cycle_state(struct kunit *test)
{
	struct rcu_work_test_context context;
	unsigned int index;

	rust_rcu_work_test_reset();
	rcu_work_test_init(&context);

	for (index = 0; index < 8; index++) {
		reinit_completion(&context.done);
		atomic_set(&context.runs, 0);
		KUNIT_ASSERT_TRUE(test, queue_rcu_work(system_dfl_wq,
						       &context.rwork));
		KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
						&context.done,
						RCU_WORK_TEST_TIMEOUT));
		flush_rcu_work(&context.rwork);
		KUNIT_EXPECT_FALSE(test, flush_rcu_work(&context.rwork));
		KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.runs));
		KUNIT_EXPECT_FALSE(test, work_pending(&context.rwork.work));
	}
	KUNIT_EXPECT_EQ(test, 8U,
			rust_rcu_work_test_count(
				RUST_RCU_WORK_STATE_STAGE_QUEUE_PUBLISHED));
	KUNIT_EXPECT_EQ(test, 8U,
			rust_rcu_work_test_count(
				RUST_RCU_WORK_STATE_STAGE_CALLBACK_QUEUED));
}

struct rcu_work_test_worker {
	struct rcu_work_test_context context;
	struct completion *gate;
	struct completion started;
	struct completion done;
	unsigned int errors;
};

struct rcu_work_test_workers {
	struct completion gate;
	struct rcu_work_test_worker workers[RCU_WORK_TEST_WORKERS];
	struct task_struct *tasks[RCU_WORK_TEST_WORKERS];
};

static const char *const rcu_work_test_worker_names[RCU_WORK_TEST_WORKERS] = {
	"rcu-work-test-0",
	"rcu-work-test-1",
	"rcu-work-test-2",
	"rcu-work-test-3",
};

static int rcu_work_test_worker_fn(void *data)
{
	struct rcu_work_test_worker *worker = data;
	struct rcu_work_test_context *context = &worker->context;
	unsigned int index;

	complete(&worker->started);
	wait_for_completion(worker->gate);

	for (index = 0; index < RCU_WORK_TEST_ITERATIONS; index++) {
		reinit_completion(&context->done);
		if (!queue_rcu_work(system_dfl_wq, &context->rwork)) {
			worker->errors++;
			break;
		}
		if (!wait_for_completion_timeout(&context->done,
						 RCU_WORK_TEST_TIMEOUT)) {
			worker->errors++;
			break;
		}
		flush_rcu_work(&context->rwork);
		if (flush_rcu_work(&context->rwork))
			worker->errors++;
		if (atomic_read(&context->runs) != index + 1)
			worker->errors++;
	}
	complete(&worker->done);
	while (!kthread_should_stop())
		schedule_timeout_uninterruptible(1);
	return 0;
}

static void rcu_work_test_concurrent_four_workers(struct kunit *test)
{
	struct rcu_work_test_workers *workers;
	struct task_struct *task;
	unsigned int index;
	int ret;

	if (num_online_cpus() < RCU_WORK_TEST_WORKERS) {
		kunit_skip(test, "four-worker RCU work requires four CPUs");
		return;
	}

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	init_completion(&workers->gate);

	for (index = 0; index < RCU_WORK_TEST_WORKERS; index++) {
		struct rcu_work_test_worker *worker = &workers->workers[index];

		rcu_work_test_init(&worker->context);
		worker->gate = &workers->gate;
		init_completion(&worker->started);
		init_completion(&worker->done);
		worker->errors = 0;
	}

	rust_rcu_work_test_reset();
	for (index = 0; index < RCU_WORK_TEST_WORKERS; index++) {
		struct rcu_work_test_worker *worker = &workers->workers[index];
		unsigned int cpu = index % num_online_cpus();

		task = kthread_create_on_cpu(rcu_work_test_worker_fn, worker,
					     cpu,
					     rcu_work_test_worker_names[index]);
		KUNIT_ASSERT_FALSE(test, IS_ERR(task));
		workers->tasks[index] = task;
		wake_up_process(task);
	}

	for (index = 0; index < RCU_WORK_TEST_WORKERS; index++)
		KUNIT_EXPECT_TRUE(test,
				  wait_for_completion_timeout(
					  &workers->workers[index].started,
					  RCU_WORK_TEST_TIMEOUT));

	complete_all(&workers->gate);
	for (index = 0; index < RCU_WORK_TEST_WORKERS; index++) {
		struct rcu_work_test_worker *worker = &workers->workers[index];
		struct task_struct *task = workers->tasks[index];

		ret = wait_for_completion_timeout(&worker->done,
						  RCU_WORK_TEST_TIMEOUT);
		KUNIT_EXPECT_TRUE(test, ret);
		KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(worker->errors));
		KUNIT_EXPECT_EQ(test, RCU_WORK_TEST_ITERATIONS,
				atomic_read(&worker->context.runs));
		kthread_stop(task);
		workers->tasks[index] = NULL;
	}
	KUNIT_EXPECT_EQ(test, RCU_WORK_TEST_WORKERS * RCU_WORK_TEST_ITERATIONS,
			rust_rcu_work_test_count(
				RUST_RCU_WORK_STATE_STAGE_QUEUE_PUBLISHED));
}

#endif /* CONFIG_RUST_RCU_WORK_STATE */

static struct kunit_case rcu_work_state_test_cases[] = {
	KUNIT_CASE(rcu_work_test_public_lifecycle),
#ifdef CONFIG_RUST_RCU_WORK_STATE
	KUNIT_CASE(rcu_work_test_duplicate_pending_state),
	KUNIT_CASE(rcu_work_test_pending_flush_state),
	KUNIT_CASE(rcu_work_test_failure_rollback),
	KUNIT_CASE(rcu_work_test_reuse_cycle_state),
	KUNIT_CASE(rcu_work_test_concurrent_four_workers),
#endif
	{}
};

static struct kunit_suite rcu_work_state_test_suite = {
	.name = "rcu-work-state",
	.test_cases = rcu_work_state_test_cases,
};

kunit_test_suite(rcu_work_state_test_suite);
