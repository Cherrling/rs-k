// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/cpumask.h>
#include <linux/delay.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/workqueue.h>
#include <linux/workqueue-rust.h>

#define WQ_POOL_TEST_TIMEOUT (2 * HZ)
#define WQ_POOL_TEST_POLL_MS 5
#define WQ_POOL_TEST_WORKERS 4

struct wq_pool_test_work {
	struct work_struct work;
	struct completion done;
	atomic_t runs;
};

struct wq_pool_test_worker {
	struct completion done;
	int index;
	bool success;
};

static void wq_pool_test_workfn(struct work_struct *work)
{
	struct wq_pool_test_work *test_work =
		container_of(work, struct wq_pool_test_work, work);

	atomic_inc(&test_work->runs);
	complete(&test_work->done);
}

static int wq_pool_test_workerfn(void *data)
{
	struct wq_pool_test_worker *worker = data;
	struct workqueue_struct *wq;

	wq = alloc_workqueue("wq-pool-kunit-%d", WQ_UNBOUND, 0, worker->index);
	if (wq) {
		worker->success = true;
		destroy_workqueue(wq);
	}
	complete(&worker->done);

	while (!kthread_should_stop())
		schedule();

	return 0;
}

static struct workqueue_attrs *wq_pool_test_attrs(void)
{
	struct workqueue_attrs *attrs;
	int cpu = cpumask_first(cpu_online_mask);

	attrs = alloc_workqueue_attrs();
	if (!attrs)
		return NULL;

	cpumask_clear(attrs->cpumask);
	cpumask_set_cpu(cpu, attrs->cpumask);
	cpumask_copy(attrs->__pod_cpumask, attrs->cpumask);
	attrs->nice = MAX_NICE;
	attrs->affn_scope = WQ_AFFN_SYSTEM;

	return attrs;
}

#ifdef CONFIG_RUST_WORKQUEUE_POOL_LIFECYCLE
static bool wq_pool_test_wait_stage(unsigned int stage, unsigned int minimum)
{
	unsigned long deadline = jiffies + WQ_POOL_TEST_TIMEOUT;

	do {
		if (rust_workqueue_pool_test_count(stage) >= minimum)
			return true;
		msleep(WQ_POOL_TEST_POLL_MS);
	} while (time_before(jiffies, deadline));

	return false;
}
#endif

static void wq_pool_test_create_destroy(struct kunit *test)
{
	struct wq_pool_test_work work;
	struct workqueue_struct *wq;

#ifdef CONFIG_RUST_WORKQUEUE_POOL_LIFECYCLE
	rust_workqueue_pool_test_reset();
#endif
	wq = alloc_workqueue("wq-pool-kunit", WQ_UNBOUND, 0);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, wq);

	memset(&work, 0, sizeof(work));
	INIT_WORK(&work.work, wq_pool_test_workfn);
	init_completion(&work.done);
	atomic_set(&work.runs, 0);
	KUNIT_EXPECT_TRUE(test, queue_work(wq, &work.work));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&work.done, WQ_POOL_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&work.runs));
	flush_workqueue(wq);
	destroy_workqueue(wq);

#ifdef CONFIG_RUST_WORKQUEUE_POOL_LIFECYCLE
	KUNIT_EXPECT_TRUE(test,
			  wq_pool_test_wait_stage(
				  RUST_WORKQUEUE_POOL_STAGE_PUT_ENTRY, 1));
	KUNIT_EXPECT_GT(test,
			rust_workqueue_pool_test_count(
				RUST_WORKQUEUE_POOL_STAGE_GET_COMPLETE),
			0);
#endif
}

static void wq_pool_test_reuse(struct kunit *test)
{
	struct workqueue_struct *first;
	struct workqueue_struct *second;

#ifdef CONFIG_RUST_WORKQUEUE_POOL_LIFECYCLE
	rust_workqueue_pool_test_reset();
#endif
	first = alloc_workqueue("wq-pool-reuse-a", WQ_UNBOUND, 0);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, first);
	second = alloc_workqueue("wq-pool-reuse-b", WQ_UNBOUND, 0);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, second);
#ifdef CONFIG_RUST_WORKQUEUE_POOL_LIFECYCLE
	KUNIT_EXPECT_GT(
		test,
		rust_workqueue_pool_test_count(RUST_WORKQUEUE_POOL_STAGE_REUSE),
		0);
#endif
	destroy_workqueue(first);
	destroy_workqueue(second);

#ifdef CONFIG_RUST_WORKQUEUE_POOL_LIFECYCLE
	KUNIT_EXPECT_TRUE(test,
			  wq_pool_test_wait_stage(
				  RUST_WORKQUEUE_POOL_STAGE_PUT_ENTRY, 1));
#endif
}

static void wq_pool_test_concurrent(struct kunit *test)
{
	struct wq_pool_test_worker workers[WQ_POOL_TEST_WORKERS];
	struct task_struct *tasks[WQ_POOL_TEST_WORKERS];
	unsigned int index;

#ifdef CONFIG_RUST_WORKQUEUE_POOL_LIFECYCLE
	rust_workqueue_pool_test_reset();
#endif
	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		memset(&workers[index], 0, sizeof(workers[index]));
		workers[index].index = index;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(wq_pool_test_workerfn,
					   &workers[index], "wq-pool-kunit-%u",
					   index);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		KUNIT_EXPECT_TRUE(test, wait_for_completion_timeout(
						&workers[index].done,
						WQ_POOL_TEST_TIMEOUT));
		KUNIT_EXPECT_TRUE(test, workers[index].success);
	}

	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[index]));

#ifdef CONFIG_RUST_WORKQUEUE_POOL_LIFECYCLE
	KUNIT_EXPECT_TRUE(test, wq_pool_test_wait_stage(
					RUST_WORKQUEUE_POOL_STAGE_PUT_ENTRY,
					WQ_POOL_TEST_WORKERS));
#endif
}

static void wq_pool_test_repeat(struct kunit *test)
{
	struct workqueue_struct *wq;
	unsigned int iteration;

	for (iteration = 0; iteration < 4; iteration++) {
		wq = alloc_workqueue("wq-pool-repeat-%u", WQ_UNBOUND, 0,
				     iteration);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, wq);
		destroy_workqueue(wq);
	}
}

static void wq_pool_test_pool_lifecycle(struct kunit *test)
{
	struct workqueue_attrs *attrs;
	int ret;

	attrs = wq_pool_test_attrs();
	KUNIT_ASSERT_NOT_NULL(test, attrs);
#ifdef CONFIG_RUST_WORKQUEUE_POOL_LIFECYCLE
	rust_workqueue_pool_test_reset();
#endif
	ret = rust_helper_workqueue_pool_test_cycle(attrs);
	KUNIT_EXPECT_EQ(test, 1, ret);
#ifdef CONFIG_RUST_WORKQUEUE_POOL_LIFECYCLE
	KUNIT_EXPECT_TRUE(test, wq_pool_test_wait_stage(
					RUST_WORKQUEUE_POOL_STAGE_RCU, 1));
#endif
	free_workqueue_attrs(attrs);
}

#ifdef CONFIG_RUST_WORKQUEUE_POOL_LIFECYCLE
static void wq_pool_test_direct_lifecycle(struct kunit *test)
{
	struct workqueue_attrs *attrs;
	int ret;

	attrs = wq_pool_test_attrs();
	KUNIT_ASSERT_NOT_NULL(test, attrs);
	rust_workqueue_pool_test_reset();

	ret = rust_helper_workqueue_pool_test_create_release(attrs);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_GT(test,
			rust_workqueue_pool_test_count(
				RUST_WORKQUEUE_POOL_STAGE_HASH_ADD),
			0);
	KUNIT_EXPECT_TRUE(test, wq_pool_test_wait_stage(
					RUST_WORKQUEUE_POOL_STAGE_RCU, 1));

	free_workqueue_attrs(attrs);
}

static void wq_pool_test_lookup_failure(struct kunit *test)
{
	static const unsigned int stages[] = {
		RUST_WORKQUEUE_POOL_STAGE_GET_ENTRY,
		RUST_WORKQUEUE_POOL_STAGE_HASH,
	};
	struct workqueue_struct *wq;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(stages); index++) {
		rust_workqueue_pool_test_reset();
		rust_workqueue_pool_test_fail_next(stages[index]);
		wq = alloc_workqueue("wq-pool-failure-%u", WQ_UNBOUND, 0,
				     index);
		KUNIT_EXPECT_NULL(test, wq);
		KUNIT_EXPECT_EQ(test, 1,
				rust_workqueue_pool_test_failure_count());
	}
}

static void wq_pool_test_create_failure(struct kunit *test)
{
	static const unsigned int stages[] = {
		RUST_WORKQUEUE_POOL_STAGE_NODE,
		RUST_WORKQUEUE_POOL_STAGE_ALLOC,
		RUST_WORKQUEUE_POOL_STAGE_INIT,
		RUST_WORKQUEUE_POOL_STAGE_ATTRS,
		RUST_WORKQUEUE_POOL_STAGE_ASSIGN_ID,
		RUST_WORKQUEUE_POOL_STAGE_CREATE_WORKER,
		RUST_WORKQUEUE_POOL_STAGE_HASH_ADD,
	};
	struct workqueue_attrs *attrs;
	unsigned int index;
	int ret;

	attrs = wq_pool_test_attrs();
	KUNIT_ASSERT_NOT_NULL(test, attrs);

	for (index = 0; index < ARRAY_SIZE(stages); index++) {
		rust_workqueue_pool_test_reset();
		rust_workqueue_pool_test_fail_next(stages[index]);
		ret = rust_helper_workqueue_pool_test_create_release(attrs);
		KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
		KUNIT_EXPECT_EQ(test, 1,
				rust_workqueue_pool_test_failure_count());

		if (stages[index] >= RUST_WORKQUEUE_POOL_STAGE_INIT)
			KUNIT_EXPECT_TRUE(test,
					  wq_pool_test_wait_stage(
						  RUST_WORKQUEUE_POOL_STAGE_RCU,
						  1));
	}

	free_workqueue_attrs(attrs);
}
#endif

static struct kunit_case wq_pool_test_cases[] = {
	KUNIT_CASE(wq_pool_test_create_destroy),
	KUNIT_CASE(wq_pool_test_reuse),
	KUNIT_CASE(wq_pool_test_concurrent),
	KUNIT_CASE(wq_pool_test_repeat),
	KUNIT_CASE(wq_pool_test_pool_lifecycle),
#ifdef CONFIG_RUST_WORKQUEUE_POOL_LIFECYCLE
	KUNIT_CASE(wq_pool_test_direct_lifecycle),
	KUNIT_CASE(wq_pool_test_lookup_failure),
	KUNIT_CASE(wq_pool_test_create_failure),
#endif
	{}
};

static struct kunit_suite wq_pool_test_suite = {
	.name = "workqueue_pool_lifecycle",
	.test_cases = wq_pool_test_cases,
};

kunit_test_suite(wq_pool_test_suite);

MODULE_DESCRIPTION("KUnit tests for unbound worker-pool lifecycle");
MODULE_LICENSE("GPL");
