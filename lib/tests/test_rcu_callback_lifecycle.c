// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/jiffies.h>
#include <linux/rcu-callback-rust.h>
#include <linux/rcupdate.h>
#include <linux/slab.h>
#include <linux/workqueue.h>

#ifdef CONFIG_RCU_LAZY
#define RCU_CALLBACK_TEST_TIMEOUT (20 * HZ)
#else
#define RCU_CALLBACK_TEST_TIMEOUT (5 * HZ)
#endif
#define RCU_CALLBACK_TEST_POLL_MS 5
#define RCU_CALLBACK_TEST_BATCH 64

struct rcu_callback_test_item {
	struct rcu_head head;
	struct completion done;
	atomic_t runs;
};

struct rcu_callback_test_work {
	struct rcu_work rwork;
	struct completion done;
};

static void rcu_callback_test_fn(struct rcu_head *head)
{
	struct rcu_callback_test_item *item =
		container_of(head, struct rcu_callback_test_item, head);

	atomic_inc(&item->runs);
	complete(&item->done);
}

static void rcu_callback_test_init(struct rcu_callback_test_item *item)
{
	memset(item, 0, sizeof(*item));
	init_rcu_head(&item->head);
	init_completion(&item->done);
	atomic_set(&item->runs, 0);
}

#ifdef CONFIG_RUST_RCU_CALLBACK_LIFECYCLE
static bool rcu_callback_test_wait_stage(unsigned int stage,
					 unsigned int minimum)
{
	unsigned long deadline = jiffies + RCU_CALLBACK_TEST_TIMEOUT;

	do {
		if (rust_rcu_callback_test_count(stage) >= minimum)
			return true;
		msleep(RCU_CALLBACK_TEST_POLL_MS);
	} while (time_before(jiffies, deadline));

	return false;
}
#endif

static void rcu_callback_test_execute(struct kunit *test)
{
	struct rcu_callback_test_item item;

#ifdef CONFIG_RUST_RCU_CALLBACK_LIFECYCLE
	rust_rcu_callback_test_reset();
#endif
	rcu_callback_test_init(&item);
	call_rcu(&item.head, rcu_callback_test_fn);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&item.done, RCU_CALLBACK_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&item.runs));
	rcu_barrier();

#ifdef CONFIG_RUST_RCU_CALLBACK_LIFECYCLE
	KUNIT_EXPECT_TRUE(test,
			  rcu_callback_test_wait_stage(
				  RUST_RCU_CALLBACK_STAGE_QUEUE_COMPLETE, 1));
	KUNIT_EXPECT_TRUE(test,
			  rcu_callback_test_wait_stage(
				  RUST_RCU_CALLBACK_STAGE_BATCH_COMPLETE, 1));
#endif
	destroy_rcu_head(&item.head);
}

static void rcu_callback_test_hurry(struct kunit *test)
{
	struct rcu_callback_test_item item;

#ifdef CONFIG_RUST_RCU_CALLBACK_LIFECYCLE
	rust_rcu_callback_test_reset();
#endif
	rcu_callback_test_init(&item);
	call_rcu_hurry(&item.head, rcu_callback_test_fn);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&item.done, RCU_CALLBACK_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&item.runs));
	rcu_barrier();

#ifdef CONFIG_RUST_RCU_CALLBACK_LIFECYCLE
	KUNIT_EXPECT_TRUE(test,
			  rcu_callback_test_wait_stage(
				  RUST_RCU_CALLBACK_STAGE_QUEUE_COMPLETE, 1));
	KUNIT_EXPECT_TRUE(test,
			  rcu_callback_test_wait_stage(
				  RUST_RCU_CALLBACK_STAGE_BATCH_COMPLETE, 1));
#endif
	destroy_rcu_head(&item.head);
}

static void rcu_callback_test_batch(struct kunit *test)
{
	struct rcu_callback_test_item *items;
	unsigned int index;

#ifdef CONFIG_RUST_RCU_CALLBACK_LIFECYCLE
	rust_rcu_callback_test_reset();
#endif
	items = kcalloc(RCU_CALLBACK_TEST_BATCH, sizeof(*items), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, items);

	for (index = 0; index < RCU_CALLBACK_TEST_BATCH; index++) {
		rcu_callback_test_init(&items[index]);
		call_rcu(&items[index].head, rcu_callback_test_fn);
	}
	for (index = 0; index < RCU_CALLBACK_TEST_BATCH; index++) {
		KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
						&items[index].done,
						RCU_CALLBACK_TEST_TIMEOUT));
		KUNIT_EXPECT_EQ(test, 1, atomic_read(&items[index].runs));
	}
	rcu_barrier();

#ifdef CONFIG_RUST_RCU_CALLBACK_LIFECYCLE
	KUNIT_EXPECT_TRUE(test, rcu_callback_test_wait_stage(
					RUST_RCU_CALLBACK_STAGE_BATCH_INVOKE,
					RCU_CALLBACK_TEST_BATCH));
#endif
	for (index = 0; index < RCU_CALLBACK_TEST_BATCH; index++)
		destroy_rcu_head(&items[index].head);
	kfree(items);
}

static void rcu_callback_test_workfn(struct work_struct *work)
{
	struct rcu_callback_test_work *test_work =
		container_of(work, struct rcu_callback_test_work, rwork.work);

	complete(&test_work->done);
}

static void rcu_callback_test_rcu_work(struct kunit *test)
{
	struct rcu_callback_test_work test_work;

#ifdef CONFIG_RUST_RCU_CALLBACK_LIFECYCLE
	rust_rcu_callback_test_reset();
#endif
	memset(&test_work, 0, sizeof(test_work));
	init_completion(&test_work.done);
	INIT_RCU_WORK(&test_work.rwork, rcu_callback_test_workfn);

	KUNIT_EXPECT_TRUE(test,
			  queue_rcu_work(system_dfl_wq, &test_work.rwork));
	KUNIT_ASSERT_TRUE(
		test, wait_for_completion_timeout(&test_work.done,
						  RCU_CALLBACK_TEST_TIMEOUT));
	flush_rcu_work(&test_work.rwork);
	KUNIT_EXPECT_FALSE(test, flush_rcu_work(&test_work.rwork));

#ifdef CONFIG_RUST_RCU_CALLBACK_LIFECYCLE
	KUNIT_EXPECT_TRUE(test,
			  rcu_callback_test_wait_stage(
				  RUST_RCU_CALLBACK_STAGE_QUEUE_COMPLETE, 1));
#endif
}

#ifdef CONFIG_RUST_RCU_CALLBACK_LIFECYCLE
static void rcu_callback_test_failure(struct kunit *test)
{
	struct rcu_callback_test_item item;

	rust_rcu_callback_test_reset();
	rcu_callback_test_init(&item);
	rust_rcu_callback_test_fail_next(RUST_RCU_CALLBACK_STAGE_QUEUE_ENTRY);
	call_rcu(&item.head, rcu_callback_test_fn);
	msleep(20);
	KUNIT_EXPECT_EQ(test, 1, rust_rcu_callback_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&item.runs));

	call_rcu(&item.head, rcu_callback_test_fn);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&item.done, RCU_CALLBACK_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&item.runs));
	rcu_barrier();
	destroy_rcu_head(&item.head);
}
#endif

static struct kunit_case rcu_callback_test_cases[] = {
	KUNIT_CASE(rcu_callback_test_execute),
	KUNIT_CASE(rcu_callback_test_hurry),
	KUNIT_CASE(rcu_callback_test_batch),
	KUNIT_CASE(rcu_callback_test_rcu_work),
#ifdef CONFIG_RUST_RCU_CALLBACK_LIFECYCLE
	KUNIT_CASE(rcu_callback_test_failure),
#endif
	{}
};

static struct kunit_suite rcu_callback_test_suite = {
	.name = "rcu_callback_lifecycle",
	.test_cases = rcu_callback_test_cases,
};

kunit_test_suite(rcu_callback_test_suite);

MODULE_DESCRIPTION("KUnit tests for Tree RCU callback lifecycle");
MODULE_LICENSE("GPL");
