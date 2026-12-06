// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/blk-mq.h>
#include <linux/blkdev.h>
#include <linux/block-request-queue-state-rust.h>
#include <linux/completion.h>
#include <linux/jiffies.h>
#include <linux/lockdep.h>
#include <linux/mutex.h>
#include <linux/percpu-refcount.h>
#include <linux/rcupdate.h>
#include <linux/slab.h>
#include <linux/wait.h>
#include <linux/workqueue.h>

#define BLK_QUEUE_TEST_WORKERS 4
#define BLK_QUEUE_TEST_ITERATIONS 256
#define BLK_QUEUE_TEST_TIMEOUT_MS 30000

struct blk_queue_test {
	struct request_queue q;
	struct completion released;
};

struct blk_queue_test_worker {
	struct work_struct work;
	struct request_queue *q;
	struct completion done;
	int error;
};

static void blk_queue_test_release(struct percpu_ref *ref)
{
	struct request_queue *q =
		container_of(ref, struct request_queue, q_usage_counter);
	struct blk_queue_test *ctx = container_of(q, struct blk_queue_test, q);

	wake_up_all(&q->mq_freeze_wq);
	complete(&ctx->released);
}

static int blk_queue_test_init(struct blk_queue_test *ctx)
{
	struct request_queue *q = &ctx->q;
	int ret;

#ifdef CONFIG_LOCKDEP
	static struct lock_class_key io_key;
	static struct lock_class_key queue_key;
#endif

	memset(ctx, 0, sizeof(*ctx));
	init_waitqueue_head(&q->mq_freeze_wq);
	mutex_init(&q->mq_freeze_lock);
	atomic_set(&q->pm_only, 0);
	init_completion(&ctx->released);
	ret = percpu_ref_init(&q->q_usage_counter, blk_queue_test_release,
			      PERCPU_REF_INIT_ATOMIC, GFP_KERNEL);
	if (ret)
		return ret;

#ifdef CONFIG_LOCKDEP
	lockdep_init_map(&q->io_lockdep_map, "blk_queue_test_io", &io_key, 0);
	lockdep_init_map(&q->q_lockdep_map, "blk_queue_test_queue", &queue_key,
			 0);
#endif
	return 0;
}

static void blk_queue_test_exit(struct kunit *test, struct blk_queue_test *ctx)
{
	struct request_queue *q = &ctx->q;
	unsigned long timeout = msecs_to_jiffies(BLK_QUEUE_TEST_TIMEOUT_MS);
	long completed;

	KUNIT_ASSERT_EQ(test, q->mq_freeze_depth, 0);
	percpu_ref_kill(&q->q_usage_counter);
	completed = wait_for_completion_timeout(&ctx->released, timeout);
	KUNIT_ASSERT_TRUE(test, completed);
	KUNIT_ASSERT_TRUE(test, percpu_ref_is_zero(&q->q_usage_counter));
	rcu_barrier();
	percpu_ref_exit(&q->q_usage_counter);
}

static void blk_queue_test_enter_exit(struct kunit *test)
{
	struct blk_queue_test ctx;
	struct request_queue *q = &ctx.q;

	KUNIT_ASSERT_EQ(test, 0, blk_queue_test_init(&ctx));
	KUNIT_EXPECT_EQ(test, 0, blk_queue_enter(q, 0));
	blk_queue_exit(q);
	KUNIT_EXPECT_EQ(test, 0, blk_queue_enter(q, BLK_MQ_REQ_NOWAIT));
	blk_queue_exit(q);
	blk_queue_test_exit(test, &ctx);
}

static void blk_queue_test_drain_entry(struct kunit *test)
{
	struct blk_queue_test ctx;
	struct request_queue *q = &ctx.q;

	KUNIT_ASSERT_EQ(test, 0, blk_queue_test_init(&ctx));
	blk_queue_start_drain(q);
	blk_queue_start_drain(q);
	KUNIT_EXPECT_EQ(test, -EAGAIN, blk_queue_enter(q, BLK_MQ_REQ_NOWAIT));

	set_bit(QUEUE_FLAG_DYING, &q->queue_flags);
	KUNIT_EXPECT_EQ(test, -ENODEV, blk_queue_enter(q, 0));
	clear_bit(QUEUE_FLAG_DYING, &q->queue_flags);

	rust_blk_queue_test_unfreeze(q);
	rust_blk_queue_test_unfreeze(q);
	KUNIT_EXPECT_EQ(test, 0, blk_queue_enter(q, BLK_MQ_REQ_NOWAIT));
	blk_queue_exit(q);
	blk_queue_test_exit(test, &ctx);
}

static void blk_queue_test_worker(struct work_struct *work)
{
	struct blk_queue_test_worker *worker =
		container_of(work, struct blk_queue_test_worker, work);
	unsigned int index;

	for (index = 0; index < BLK_QUEUE_TEST_ITERATIONS; index++) {
		if (blk_queue_enter(worker->q, BLK_MQ_REQ_NOWAIT)) {
			worker->error = -EAGAIN;
			break;
		}
		blk_queue_exit(worker->q);
	}

	complete(&worker->done);
}

static void blk_queue_test_concurrent(struct kunit *test)
{
	struct blk_queue_test_worker *workers;
	struct blk_queue_test ctx;
	unsigned int index;

	KUNIT_ASSERT_EQ(test, 0, blk_queue_test_init(&ctx));
	workers = kunit_kcalloc(test, BLK_QUEUE_TEST_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	if (!IS_ENABLED(CONFIG_SMP)) {
		kunit_skip(test, "requires SMP worker concurrency");
		return;
	}

	for (index = 0; index < BLK_QUEUE_TEST_WORKERS; index++) {
		workers[index].q = &ctx.q;
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, blk_queue_test_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}

	for (index = 0; index < BLK_QUEUE_TEST_WORKERS; index++) {
		unsigned long timeout =
			msecs_to_jiffies(BLK_QUEUE_TEST_TIMEOUT_MS);
		long completed;

		completed = wait_for_completion_timeout(&workers[index].done,
							timeout);
		KUNIT_ASSERT_TRUE(test, completed);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
	}

	blk_queue_test_exit(test, &ctx);
}

#ifdef CONFIG_RUST_BLOCK_REQUEST_QUEUE_STATE
static void blk_queue_test_failure_recovery(struct kunit *test)
{
	struct blk_queue_test ctx;
	struct request_queue *q = &ctx.q;
	unsigned int stage;

	KUNIT_ASSERT_EQ(test, 0, blk_queue_test_init(&ctx));
	rust_block_request_queue_state_test_reset();
	stage = RUST_BLOCK_REQUEST_QUEUE_STATE_TEST_FAIL_ENTER;
	rust_block_request_queue_state_test_fail_next(stage);

	KUNIT_EXPECT_EQ(test, -EIO, blk_queue_enter(q, 0));
	KUNIT_EXPECT_EQ(test, 1,
			rust_block_request_queue_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0, blk_queue_enter(q, 0));
	blk_queue_exit(q);
	rust_block_request_queue_state_test_reset();
	blk_queue_test_exit(test, &ctx);
}
#endif

static struct kunit_case block_request_queue_state_test_cases[] = {
	KUNIT_CASE(blk_queue_test_enter_exit),
	KUNIT_CASE(blk_queue_test_drain_entry),
	KUNIT_CASE(blk_queue_test_concurrent),
#ifdef CONFIG_RUST_BLOCK_REQUEST_QUEUE_STATE
	KUNIT_CASE(blk_queue_test_failure_recovery),
#endif
	{}
};

static struct kunit_suite block_request_queue_state_test_suite = {
	.name = "block_request_queue_state",
	.test_cases = block_request_queue_state_test_cases,
};

kunit_test_suite(block_request_queue_state_test_suite);
