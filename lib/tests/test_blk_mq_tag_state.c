// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/blk-mq.h>
#include <linux/blk-mq-tag-state-rust.h>
#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/kthread.h>
#include <linux/slab.h>
#include <linux/workqueue.h>

#include "../../block/blk-mq.h"

#define TAG_TEST_WORKERS 4
#define TAG_TEST_ITERATIONS 256
#define TAG_TEST_TIMEOUT_MS 30000

struct blk_mq_tag_test {
	struct request_queue q;
	struct blk_mq_hw_ctx hctx;
	struct blk_mq_ctx ctx;
	struct blk_mq_tag_set set;
	struct blk_mq_tags *tags;
};

struct blk_mq_tag_test_worker {
	struct work_struct work;
	struct blk_mq_tag_test *test;
	struct blk_mq_hw_ctx hctx;
	struct blk_mq_alloc_data data;
	struct completion done;
	int error;
};

struct blk_mq_tag_test_wait {
	struct work_struct work;
	struct blk_mq_tag_test *test;
	struct blk_mq_alloc_data data;
	struct completion done;
	unsigned int tag;
};

static struct blk_mq_tag_test *blk_mq_tag_test_alloc(struct kunit *test,
						     unsigned int total_tags,
						     unsigned int reserved_tags)
{
	struct blk_mq_tag_test *ctx;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	ctx->tags =
		blk_mq_init_tags(total_tags, reserved_tags, 0, NUMA_NO_NODE);
	KUNIT_ASSERT_NOT_NULL(test, ctx->tags);

	ctx->set.shared_tags = ctx->tags;
	ctx->set.reserved_tags = reserved_tags;
	ctx->q.tag_set = &ctx->set;
	ctx->q.sched_shared_tags = ctx->tags;
	ctx->hctx.queue = &ctx->q;
	ctx->hctx.tags = ctx->tags;
	ctx->hctx.sched_tags = ctx->tags;
	ctx->hctx.queue_num = 3;
	atomic_set(&ctx->hctx.wait_index, 0);
	ctx->ctx.cpu = 0;
	return ctx;
}

static void blk_mq_tag_test_free(struct blk_mq_tag_test *ctx)
{
	blk_mq_free_tags(&ctx->set, ctx->tags);
}

static void blk_mq_tag_test_data_init(struct blk_mq_tag_test *ctx,
				      struct blk_mq_alloc_data *data,
				      blk_mq_req_flags_t flags)
{
	memset(data, 0, sizeof(*data));
	data->q = &ctx->q;
	data->hctx = &ctx->hctx;
	data->ctx = &ctx->ctx;
	data->flags = flags;
}

static void blk_mq_tag_test_alloc_release(struct kunit *test)
{
	struct blk_mq_alloc_data data;
	struct blk_mq_tag_test *ctx;
	unsigned int tag;

	ctx = blk_mq_tag_test_alloc(test, 8, 2);
	blk_mq_tag_test_data_init(ctx, &data, 0);

	tag = blk_mq_get_tag(&data);
	KUNIT_EXPECT_TRUE(test, tag >= 2 && tag < 8);
	blk_mq_put_tag(ctx->tags, &ctx->ctx, tag);

	blk_mq_tag_test_data_init(ctx, &data, BLK_MQ_REQ_RESERVED);
	tag = blk_mq_get_tag(&data);
	KUNIT_EXPECT_TRUE(test, tag < 2);
	blk_mq_put_tag(ctx->tags, &ctx->ctx, tag);

	blk_mq_tag_test_data_init(ctx, &data, BLK_MQ_REQ_NOWAIT);
	for (tag = 2; tag < 8; tag++)
		KUNIT_ASSERT_TRUE(test, blk_mq_get_tag(&data) != BLK_MQ_NO_TAG);
	KUNIT_EXPECT_EQ(test, BLK_MQ_NO_TAG, blk_mq_get_tag(&data));
	for (tag = 2; tag < 8; tag++)
		blk_mq_put_tag(ctx->tags, &ctx->ctx, tag);

	blk_mq_tag_test_free(ctx);
}

static void blk_mq_tag_test_batch(struct kunit *test)
{
	struct blk_mq_alloc_data data;
	struct blk_mq_tag_test *ctx;
	unsigned long mask;
	unsigned int offset;
	int tags[4];
	int nr = 0;
	int i;

	ctx = blk_mq_tag_test_alloc(test, 16, 2);
	blk_mq_tag_test_data_init(ctx, &data, 0);
	mask = blk_mq_get_tags(&data, 2, &offset);
	KUNIT_ASSERT_NE(test, 0, mask);

	for (i = 0; i < 64 && mask; i++) {
		if (!(mask & (1UL << i)))
			continue;
		tags[nr++] = offset + i;
	}
	KUNIT_EXPECT_GT(test, nr, 0);
	blk_mq_put_tags(ctx->tags, tags, nr);
	blk_mq_tag_test_free(ctx);
}

static void blk_mq_tag_test_busy_idle(struct kunit *test)
{
	struct blk_mq_tag_test *ctx;

	ctx = blk_mq_tag_test_alloc(test, 8, 2);
	__blk_mq_tag_busy(&ctx->hctx);
	__blk_mq_tag_busy(&ctx->hctx);
	KUNIT_EXPECT_EQ(test, 1, ctx->tags->active_queues);
	__blk_mq_tag_idle(&ctx->hctx);
	__blk_mq_tag_idle(&ctx->hctx);
	KUNIT_EXPECT_EQ(test, 0, ctx->tags->active_queues);
	blk_mq_tag_test_free(ctx);
}

static void blk_mq_tag_test_resize(struct kunit *test)
{
	struct blk_mq_tag_test *ctx;

	ctx = blk_mq_tag_test_alloc(test, 16, 2);
	blk_mq_tag_resize_shared_tags(&ctx->set, 8);
	KUNIT_EXPECT_EQ(test, 6, ctx->tags->bitmap_tags.sb.depth);
	blk_mq_tag_update_sched_shared_tags(&ctx->q, 9);
	KUNIT_EXPECT_EQ(test, 7, ctx->tags->bitmap_tags.sb.depth);
	blk_mq_tag_test_free(ctx);
}

static void blk_mq_tag_test_driver_tag(struct kunit *test)
{
	struct blk_mq_tag_test *ctx;
	struct request rq = {};

	ctx = blk_mq_tag_test_alloc(test, 8, 2);
	rq.mq_hctx = &ctx->hctx;
	rq.internal_tag = 2;
	KUNIT_ASSERT_TRUE(test, __blk_mq_alloc_driver_tag(&rq));
	KUNIT_EXPECT_TRUE(test, rq.tag >= 2 && rq.tag < 8);
	blk_mq_put_tag(ctx->tags, &ctx->ctx, rq.tag);

	rq.tag = BLK_MQ_NO_TAG;
	rq.internal_tag = 0;
	KUNIT_ASSERT_TRUE(test, __blk_mq_alloc_driver_tag(&rq));
	KUNIT_EXPECT_TRUE(test, rq.tag >= 0 && rq.tag < 2);
	blk_mq_put_tag(ctx->tags, &ctx->ctx, rq.tag);
	blk_mq_tag_test_free(ctx);
}

static void blk_mq_tag_test_unique_tag(struct kunit *test)
{
	struct blk_mq_tag_test *ctx;
	struct request rq = {};

	ctx = blk_mq_tag_test_alloc(test, 4, 0);
	rq.mq_hctx = &ctx->hctx;
	rq.tag = 5;
	KUNIT_EXPECT_EQ(test, (3U << BLK_MQ_UNIQUE_TAG_BITS) | 5U,
			blk_mq_unique_tag(&rq));
	blk_mq_tag_test_free(ctx);
}

static void blk_mq_tag_test_worker(struct work_struct *work)
{
	struct blk_mq_tag_test_worker *worker =
		container_of(work, struct blk_mq_tag_test_worker, work);
	struct blk_mq_tag_test *ctx = worker->test;
	unsigned int index;

	for (index = 0; index < TAG_TEST_ITERATIONS; index++) {
		unsigned int tag;

		__blk_mq_tag_busy(&worker->hctx);
		tag = blk_mq_get_tag(&worker->data);
		if (tag == BLK_MQ_NO_TAG) {
			worker->error = -EAGAIN;
			break;
		}
		blk_mq_put_tag(ctx->tags, &ctx->ctx, tag);
		__blk_mq_tag_idle(&worker->hctx);
	}

	complete(&worker->done);
}

static void blk_mq_tag_test_concurrent(struct kunit *test)
{
	struct blk_mq_tag_test_worker *workers;
	struct blk_mq_tag_test *ctx;
	unsigned int index;

	ctx = blk_mq_tag_test_alloc(test, 16, 2);
	workers = kunit_kcalloc(test, TAG_TEST_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	if (!IS_ENABLED(CONFIG_SMP)) {
		kunit_skip(test, "requires SMP worker concurrency");
		return;
	}

	for (index = 0; index < TAG_TEST_WORKERS; index++) {
		workers[index].test = ctx;
		workers[index].hctx.queue = &ctx->q;
		workers[index].hctx.queue_num = index + 1;
		workers[index].hctx.tags = ctx->tags;
		workers[index].hctx.sched_tags = ctx->tags;
		atomic_set(&workers[index].hctx.wait_index, 0);
		blk_mq_tag_test_data_init(ctx, &workers[index].data, 0);
		workers[index].data.hctx = &workers[index].hctx;
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, blk_mq_tag_test_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}

	for (index = 0; index < TAG_TEST_WORKERS; index++) {
		unsigned long timeout = msecs_to_jiffies(TAG_TEST_TIMEOUT_MS);
		long completed;

		completed = wait_for_completion_timeout(&workers[index].done,
							timeout);
		KUNIT_ASSERT_TRUE(test, completed);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
	}

	KUNIT_EXPECT_EQ(test, 0, ctx->tags->active_queues);
	blk_mq_tag_test_free(ctx);
}

#ifdef CONFIG_RUST_BLOCK_MQ_TAG_STATE
enum tag_test_stage {
	RM_GET_TAG = RUST_BLK_MQ_TAG_STATE_TEST_FAIL_GET_TAG,
	RM_DRIVER_TAG = RUST_BLK_MQ_TAG_STATE_TEST_FAIL_DRIVER_TAG,
};

static void blk_mq_tag_test_failure_recovery(struct kunit *test)
{
	struct blk_mq_alloc_data data;
	struct blk_mq_tag_test *ctx;
	struct request rq = {};
	unsigned int tag;

	ctx = blk_mq_tag_test_alloc(test, 8, 2);
	blk_mq_tag_test_data_init(ctx, &data, 0);
	rust_blk_mq_tag_state_test_reset();

	rust_blk_mq_tag_state_test_fail_next(RM_GET_TAG);
	KUNIT_EXPECT_EQ(test, BLK_MQ_NO_TAG, blk_mq_get_tag(&data));
	KUNIT_EXPECT_EQ(test, 1U, rust_blk_mq_tag_state_test_failure_count());
	tag = blk_mq_get_tag(&data);
	KUNIT_ASSERT_NE(test, BLK_MQ_NO_TAG, tag);
	blk_mq_put_tag(ctx->tags, &ctx->ctx, tag);

	rq.mq_hctx = &ctx->hctx;
	rq.internal_tag = 2;
	rust_blk_mq_tag_state_test_fail_next(RM_DRIVER_TAG);
	KUNIT_EXPECT_FALSE(test, __blk_mq_alloc_driver_tag(&rq));
	KUNIT_EXPECT_EQ(test, 2U, rust_blk_mq_tag_state_test_failure_count());
	KUNIT_ASSERT_TRUE(test, __blk_mq_alloc_driver_tag(&rq));
	blk_mq_put_tag(ctx->tags, &ctx->ctx, rq.tag);
	rust_blk_mq_tag_state_test_reset();
	blk_mq_tag_test_free(ctx);
}

static void blk_mq_tag_test_wait_worker(struct work_struct *work)
{
	struct blk_mq_tag_test_wait *wait =
		container_of(work, struct blk_mq_tag_test_wait, work);

	wait->tag = blk_mq_get_tag(&wait->data);
	complete(&wait->done);
}

static void blk_mq_tag_test_wait(struct kunit *test)
{
	struct blk_mq_tag_test_wait wait = {};
	struct blk_mq_tag_test *ctx;
	unsigned int tag;
	unsigned int index;
	long completed;

	ctx = blk_mq_tag_test_alloc(test, 1, 0);
	blk_mq_tag_test_data_init(ctx, &wait.data, 0);
	wait.test = ctx;
	init_completion(&wait.done);
	INIT_WORK(&wait.work, blk_mq_tag_test_wait_worker);

	tag = blk_mq_get_tag(&wait.data);
	KUNIT_ASSERT_NE(test, BLK_MQ_NO_TAG, tag);
	rust_blk_mq_tag_state_test_reset();
	rust_blk_mq_tag_state_test_wait_mode(true);
	queue_work(system_dfl_wq, &wait.work);

	for (index = 0; index < 30000; index++) {
		if (rust_blk_mq_tag_state_test_wait_count())
			break;
		usleep_range(100, 200);
	}
	KUNIT_ASSERT_LT(test, index, 30000);
	blk_mq_put_tag(ctx->tags, &ctx->ctx, tag);
	completed =
		wait_for_completion_timeout(&wait.done, msecs_to_jiffies(5000));
	KUNIT_ASSERT_TRUE(test, completed);
	KUNIT_EXPECT_NE(test, BLK_MQ_NO_TAG, wait.tag);
	blk_mq_put_tag(ctx->tags, &ctx->ctx, wait.tag);
	rust_blk_mq_tag_state_test_wait_mode(false);
	rust_blk_mq_tag_state_test_reset();
	blk_mq_tag_test_free(ctx);
}
#endif

static struct kunit_case blk_mq_tag_state_test_cases[] = {
	KUNIT_CASE(blk_mq_tag_test_alloc_release),
	KUNIT_CASE(blk_mq_tag_test_batch),
	KUNIT_CASE(blk_mq_tag_test_busy_idle),
	KUNIT_CASE(blk_mq_tag_test_resize),
	KUNIT_CASE(blk_mq_tag_test_driver_tag),
	KUNIT_CASE(blk_mq_tag_test_unique_tag),
	KUNIT_CASE(blk_mq_tag_test_concurrent),
#ifdef CONFIG_RUST_BLOCK_MQ_TAG_STATE
	KUNIT_CASE(blk_mq_tag_test_failure_recovery),
	KUNIT_CASE(blk_mq_tag_test_wait),
#endif
	{}
};

static struct kunit_suite blk_mq_tag_state_test_suite = {
	.name = "blk_mq_tag_state",
	.test_cases = blk_mq_tag_state_test_cases,
};

kunit_test_suite(blk_mq_tag_state_test_suite);
