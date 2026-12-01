// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/cpumask.h>
#include <linux/delay.h>
#include <linux/jiffies.h>
#include <linux/slab.h>
#include <linux/workqueue.h>
#include <linux/workqueue-rust.h>

#define WQ_WORK_TEST_TIMEOUT (5 * HZ)
#define WQ_WORK_TEST_POLL_MS 5
#define WQ_WORK_TEST_CONCURRENT 32

struct wq_work_test_item {
	struct work_struct work;
	struct completion started;
	struct completion gate;
	struct completion done;
	atomic_t runs;
	bool wait_for_gate;
};

static void wq_work_test_workfn(struct work_struct *work)
{
	struct wq_work_test_item *item =
		container_of(work, struct wq_work_test_item, work);

	atomic_inc(&item->runs);
	complete(&item->started);
	if (item->wait_for_gate)
		wait_for_completion(&item->gate);
	complete(&item->done);
}

static void wq_work_test_init(struct wq_work_test_item *item,
			      bool wait_for_gate)
{
	memset(item, 0, sizeof(*item));
	INIT_WORK(&item->work, wq_work_test_workfn);
	init_completion(&item->started);
	init_completion(&item->gate);
	init_completion(&item->done);
	atomic_set(&item->runs, 0);
	item->wait_for_gate = wait_for_gate;
}

#ifdef CONFIG_RUST_WORKQUEUE_WORK_LIFECYCLE
static bool wq_work_test_wait_stage(unsigned int stage, unsigned int minimum)
{
	unsigned long deadline = jiffies + WQ_WORK_TEST_TIMEOUT;

	do {
		if (rust_workqueue_work_test_count(stage) >= minimum)
			return true;
		msleep(WQ_WORK_TEST_POLL_MS);
	} while (time_before(jiffies, deadline));

	return false;
}
#endif

static void wq_work_test_execute(struct kunit *test)
{
	struct wq_work_test_item item;
	struct workqueue_struct *wq;

#ifdef CONFIG_RUST_WORKQUEUE_WORK_LIFECYCLE
	rust_workqueue_work_test_reset();
#endif
	wq = alloc_workqueue("wq-work-execute", WQ_UNBOUND, 0);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, wq);
	wq_work_test_init(&item, false);

	KUNIT_EXPECT_TRUE(test, queue_work(wq, &item.work));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&item.done, WQ_WORK_TEST_TIMEOUT));
	flush_workqueue(wq);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&item.runs));

#ifdef CONFIG_RUST_WORKQUEUE_WORK_LIFECYCLE
	KUNIT_EXPECT_GT(test,
			rust_workqueue_work_test_count(
				RUST_WORKQUEUE_WORK_STAGE_QUEUE_ACTIVE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_workqueue_work_test_count(
				RUST_WORKQUEUE_WORK_STAGE_QUEUE_KICK),
			0);
	KUNIT_EXPECT_TRUE(
		test, wq_work_test_wait_stage(
			      RUST_WORKQUEUE_WORK_STAGE_PROCESS_COMPLETE, 1));
#endif
	destroy_workqueue(wq);
}

static void wq_work_test_active_limit(struct kunit *test)
{
	struct wq_work_test_item first;
	struct wq_work_test_item second;
	struct workqueue_struct *wq;

#ifdef CONFIG_RUST_WORKQUEUE_WORK_LIFECYCLE
	rust_workqueue_work_test_reset();
#endif
	wq = alloc_workqueue("wq-work-active", WQ_UNBOUND, 1);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, wq);
	wq_work_test_init(&first, true);
	wq_work_test_init(&second, false);

	KUNIT_EXPECT_TRUE(test, queue_work(wq, &first.work));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&first.started, WQ_WORK_TEST_TIMEOUT));
	KUNIT_EXPECT_TRUE(test, queue_work(wq, &second.work));
#ifdef CONFIG_RUST_WORKQUEUE_WORK_LIFECYCLE
	KUNIT_EXPECT_GT(test,
			rust_workqueue_work_test_count(
				RUST_WORKQUEUE_WORK_STAGE_QUEUE_INACTIVE),
			0);
#endif

	complete(&first.gate);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&first.done, WQ_WORK_TEST_TIMEOUT));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&second.done, WQ_WORK_TEST_TIMEOUT));
	flush_workqueue(wq);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&first.runs));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&second.runs));
	destroy_workqueue(wq);
}

static void wq_work_test_concurrent(struct kunit *test)
{
	struct wq_work_test_item *items;
	struct workqueue_struct *wq;
	unsigned int index;

#ifdef CONFIG_RUST_WORKQUEUE_WORK_LIFECYCLE
	rust_workqueue_work_test_reset();
#endif
	wq = alloc_workqueue("wq-work-concurrent", WQ_UNBOUND, 0);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, wq);
	items = kcalloc(WQ_WORK_TEST_CONCURRENT, sizeof(*items), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, items);

	for (index = 0; index < WQ_WORK_TEST_CONCURRENT; index++) {
		wq_work_test_init(&items[index], false);
		KUNIT_ASSERT_TRUE(test, queue_work(wq, &items[index].work));
	}
	for (index = 0; index < WQ_WORK_TEST_CONCURRENT; index++) {
		KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
						&items[index].done,
						WQ_WORK_TEST_TIMEOUT));
		KUNIT_EXPECT_EQ(test, 1, atomic_read(&items[index].runs));
	}
	flush_workqueue(wq);

#ifdef CONFIG_RUST_WORKQUEUE_WORK_LIFECYCLE
	KUNIT_EXPECT_TRUE(test,
			  wq_work_test_wait_stage(
				  RUST_WORKQUEUE_WORK_STAGE_PROCESS_COMPLETE,
				  WQ_WORK_TEST_CONCURRENT));
#endif
	kfree(items);
	destroy_workqueue(wq);
}

static void wq_work_test_duplicate_requeue(struct kunit *test)
{
	struct wq_work_test_item blocker;
	struct wq_work_test_item item;
	struct workqueue_struct *wq;

#ifdef CONFIG_RUST_WORKQUEUE_WORK_LIFECYCLE
	rust_workqueue_work_test_reset();
#endif
	wq = alloc_workqueue("wq-work-requeue", WQ_UNBOUND, 1);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, wq);
	wq_work_test_init(&blocker, true);
	wq_work_test_init(&item, false);

	KUNIT_EXPECT_TRUE(test, queue_work(wq, &blocker.work));
	KUNIT_ASSERT_TRUE(test,
			  wait_for_completion_timeout(&blocker.started,
						      WQ_WORK_TEST_TIMEOUT));
	KUNIT_EXPECT_TRUE(test, queue_work(wq, &item.work));
	KUNIT_EXPECT_FALSE(test, queue_work(wq, &item.work));
	complete(&blocker.gate);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&blocker.done, WQ_WORK_TEST_TIMEOUT));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&item.done, WQ_WORK_TEST_TIMEOUT));
	flush_workqueue(wq);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&item.runs));

	reinit_completion(&item.done);
	KUNIT_EXPECT_TRUE(test, queue_work(wq, &item.work));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&item.done, WQ_WORK_TEST_TIMEOUT));
	flush_workqueue(wq);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&item.runs));
	destroy_workqueue(wq);
}

#ifdef CONFIG_RUST_WORKQUEUE_WORK_LIFECYCLE
static void wq_work_test_queue_failure(struct kunit *test)
{
	static const unsigned int stages[] = {
		RUST_WORKQUEUE_WORK_STAGE_QUEUE_ENTRY,
		RUST_WORKQUEUE_WORK_STAGE_QUEUE_CPU,
		RUST_WORKQUEUE_WORK_STAGE_QUEUE_LOCK,
		RUST_WORKQUEUE_WORK_STAGE_QUEUE_PREPARE,
	};
	struct workqueue_struct *wq;
	unsigned int index;

	wq = alloc_workqueue("wq-work-failure", WQ_UNBOUND, 0);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, wq);

	for (index = 0; index < ARRAY_SIZE(stages); index++) {
		struct wq_work_test_item item;

		rust_workqueue_work_test_reset();
		rust_workqueue_work_test_fail_next(stages[index]);
		wq_work_test_init(&item, false);

		KUNIT_EXPECT_TRUE(test, queue_work(wq, &item.work));
		KUNIT_EXPECT_EQ(test, 1,
				rust_workqueue_work_test_failure_count());
		KUNIT_EXPECT_TRUE(test, queue_work(wq, &item.work));
		KUNIT_ASSERT_TRUE(test,
				  wait_for_completion_timeout(
					  &item.done, WQ_WORK_TEST_TIMEOUT));
		flush_workqueue(wq);
		KUNIT_EXPECT_EQ(test, 1, atomic_read(&item.runs));
	}

	destroy_workqueue(wq);
}

static void wq_work_test_process_failure(struct kunit *test)
{
	struct wq_work_test_item item;
	struct workqueue_struct *wq;

	rust_workqueue_work_test_reset();
	wq = alloc_workqueue("wq-work-process-failure", WQ_UNBOUND, 0);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, wq);
	wq_work_test_init(&item, false);
	rust_workqueue_work_test_fail_next(
		RUST_WORKQUEUE_WORK_STAGE_PROCESS_ENTRY);

	KUNIT_EXPECT_TRUE(test, queue_work(wq, &item.work));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&item.done, WQ_WORK_TEST_TIMEOUT));
	flush_workqueue(wq);
	KUNIT_EXPECT_EQ(test, 1, rust_workqueue_work_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&item.runs));
	destroy_workqueue(wq);
}
#endif

static struct kunit_case wq_work_test_cases[] = {
	KUNIT_CASE(wq_work_test_execute),
	KUNIT_CASE(wq_work_test_active_limit),
	KUNIT_CASE(wq_work_test_concurrent),
	KUNIT_CASE(wq_work_test_duplicate_requeue),
#ifdef CONFIG_RUST_WORKQUEUE_WORK_LIFECYCLE
	KUNIT_CASE(wq_work_test_queue_failure),
	KUNIT_CASE(wq_work_test_process_failure),
#endif
	{}
};

static struct kunit_suite wq_work_test_suite = {
	.name = "workqueue_work_lifecycle",
	.test_cases = wq_work_test_cases,
};

kunit_test_suite(wq_work_test_suite);

MODULE_DESCRIPTION("KUnit tests for work-item queue and execution lifecycle");
MODULE_LICENSE("GPL");
