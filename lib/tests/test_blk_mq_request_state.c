// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/blk-mq.h>
#include <linux/blk-mq-request-state-rust.h>
#include <linux/blkdev.h>
#include <linux/completion.h>
#include <linux/cpumask.h>
#include <linux/jiffies.h>
#include <linux/lockdep.h>
#include <linux/mutex.h>
#include <linux/percpu-refcount.h>
#include <linux/percpu.h>
#include <linux/rcupdate.h>
#include <linux/slab.h>
#include <linux/timer.h>
#include <linux/wait.h>
#include <linux/workqueue.h>

#include "../../block/blk-mq.h"

#define REQUEST_TEST_WORKERS 4
#define REQUEST_TEST_ITERATIONS 64
#define REQUEST_TEST_TIMEOUT_MS 30000

struct blk_mq_request_test_cb {
	atomic_t calls;
};

struct blk_mq_request_test {
	struct request_queue q;
	struct blk_mq_tag_set set;
	struct blk_mq_hw_ctx hctx;
	struct blk_mq_ops ops;
	struct blk_mq_tags *tags;
	struct request *requests;
	struct blk_mq_hw_ctx *queue_hw_ctx[1];
	struct completion released;
	cpumask_var_t cpumask;
};

struct blk_mq_request_test_worker {
	struct work_struct work;
	struct blk_mq_request_test *ctx;
	struct completion done;
	struct blk_mq_request_test_cb cb;
	int error;
};

static void blk_mq_request_test_timeout(struct timer_list *timer)
{
}

static void blk_mq_request_test_complete(struct request *rq)
{
	struct blk_mq_request_test_cb *cb = rq->end_io_data;

	atomic_inc(&cb->calls);
}

static enum rq_end_io_ret
blk_mq_request_test_end_io_free(struct request *rq, blk_status_t error,
				const struct io_comp_batch *iob)
{
	struct blk_mq_request_test_cb *cb = rq->end_io_data;

	atomic_inc(&cb->calls);
	return RQ_END_IO_FREE;
}

static enum rq_end_io_ret
blk_mq_request_test_end_io_keep(struct request *rq, blk_status_t error,
				const struct io_comp_batch *iob)
{
	struct blk_mq_request_test_cb *cb = rq->end_io_data;

	atomic_inc(&cb->calls);
	return RQ_END_IO_NONE;
}

static void blk_mq_request_test_release(struct percpu_ref *ref)
{
	struct request_queue *q =
		container_of(ref, struct request_queue, q_usage_counter);
	struct blk_mq_request_test *ctx =
		container_of(q, struct blk_mq_request_test, q);

	wake_up_all(&q->mq_freeze_wq);
	complete(&ctx->released);
}

static void blk_mq_request_test_init(struct kunit *test,
				     struct blk_mq_request_test *ctx,
				     unsigned int nr_tags,
				     unsigned int reserved_tags)
{
	struct request_queue *q = &ctx->q;
	struct blk_mq_hw_ctx *hctx = &ctx->hctx;
	unsigned int cpu;
	unsigned int type;
	unsigned int index;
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
	ret = percpu_ref_init(&q->q_usage_counter, blk_mq_request_test_release,
			      PERCPU_REF_INIT_ATOMIC, GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, 0, ret);

#ifdef CONFIG_LOCKDEP
	lockdep_init_map(&q->io_lockdep_map, "blk_mq_request_test_io", &io_key,
			 0);
	lockdep_init_map(&q->q_lockdep_map, "blk_mq_request_test_queue",
			 &queue_key, 0);
#endif

	timer_setup(&q->timeout, blk_mq_request_test_timeout, 0);
	q->rq_timeout = 60 * HZ;

	KUNIT_ASSERT_TRUE(test, alloc_cpumask_var(&ctx->cpumask, GFP_KERNEL));
	cpumask_clear(ctx->cpumask);
	cpumask_set_cpu(0, ctx->cpumask);
	KUNIT_ASSERT_TRUE(test, alloc_cpumask_var(&hctx->cpumask, GFP_KERNEL));
	cpumask_copy(hctx->cpumask, ctx->cpumask);

	ctx->tags = blk_mq_init_tags(nr_tags, reserved_tags, 0, NUMA_NO_NODE);
	KUNIT_ASSERT_NOT_NULL(test, ctx->tags);
	ctx->requests = kunit_kcalloc(test, nr_tags, sizeof(*ctx->requests),
				      GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx->requests);
	ctx->tags->static_rqs = kunit_kcalloc(
		test, nr_tags, sizeof(*ctx->tags->static_rqs), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx->tags->static_rqs);
	ctx->tags->rqs = kunit_kcalloc(test, nr_tags, sizeof(*ctx->tags->rqs),
				       GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx->tags->rqs);
	for (index = 0; index < nr_tags; index++)
		ctx->tags->static_rqs[index] = &ctx->requests[index];

	ctx->set.shared_tags = ctx->tags;
	ctx->set.reserved_tags = reserved_tags;
	ctx->set.queue_depth = nr_tags;
	q->tag_set = &ctx->set;
	q->sched_shared_tags = ctx->tags;
	q->nr_hw_queues = 1;
	q->queue_hw_ctx = ctx->queue_hw_ctx;
	ctx->queue_hw_ctx[0] = hctx;

	hctx->queue = q;
	hctx->tags = ctx->tags;
	hctx->sched_tags = ctx->tags;
	hctx->queue_num = 3;
	hctx->type = HCTX_TYPE_DEFAULT;
	hctx->nr_ctx = 1;
	atomic_set(&hctx->wait_index, 0);

	ctx->ops.complete = blk_mq_request_test_complete;
	q->mq_ops = &ctx->ops;

	q->queue_ctx = alloc_percpu(struct blk_mq_ctx);
	KUNIT_ASSERT_NOT_NULL(test, q->queue_ctx);
	for_each_possible_cpu(cpu) {
		struct blk_mq_ctx *queue_ctx = per_cpu_ptr(q->queue_ctx, cpu);

		queue_ctx->cpu = cpu;
		queue_ctx->queue = q;
		for (type = 0; type < HCTX_MAX_TYPES; type++)
			queue_ctx->hctxs[type] = hctx;
	}
}

static void blk_mq_request_test_exit(struct kunit *test,
				     struct blk_mq_request_test *ctx)
{
	struct request_queue *q = &ctx->q;
	unsigned long timeout = msecs_to_jiffies(REQUEST_TEST_TIMEOUT_MS);
	long completed;

	timer_shutdown_sync(&q->timeout);
	KUNIT_ASSERT_EQ(test, q->mq_freeze_depth, 0);
	percpu_ref_kill(&q->q_usage_counter);
	completed = wait_for_completion_timeout(&ctx->released, timeout);
	KUNIT_ASSERT_TRUE(test, completed);
	KUNIT_ASSERT_TRUE(test, percpu_ref_is_zero(&q->q_usage_counter));
	rcu_barrier();
	percpu_ref_exit(&q->q_usage_counter);
	free_percpu(q->queue_ctx);
	free_cpumask_var(ctx->hctx.cpumask);
	free_cpumask_var(ctx->cpumask);
	blk_mq_free_tags(&ctx->set, ctx->tags);
}

static void blk_mq_request_test_alloc_free(struct kunit *test)
{
	struct blk_mq_request_test *ctx;
	struct request *rq;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_request_test_init(test, ctx, 4, 1);
	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_READ, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	KUNIT_EXPECT_PTR_EQ(test, rq->q, &ctx->q);
	KUNIT_EXPECT_PTR_EQ(test, rq->mq_hctx, &ctx->hctx);
	KUNIT_EXPECT_EQ(test, MQ_RQ_IDLE, rq->state);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&rq->ref));

	blk_mq_free_request(rq);
	KUNIT_EXPECT_PTR_EQ(test, rq->mq_hctx, NULL);
	KUNIT_EXPECT_EQ(test, MQ_RQ_IDLE, rq->state);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&rq->ref));
	blk_mq_request_test_exit(test, ctx);
}

static void blk_mq_request_test_cached_batch(struct kunit *test)
{
	struct blk_mq_request_test *ctx;
	struct blk_plug plug;
	struct request *first;
	struct request *second;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_request_test_init(test, ctx, 256, 0);
	blk_start_plug(&plug);
	plug.nr_ios = 2;

	first = blk_mq_alloc_request(&ctx->q, REQ_OP_WRITE, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(first));
	KUNIT_EXPECT_FALSE(test, rq_list_empty(&plug.cached_rqs));
	second = blk_mq_alloc_request(&ctx->q, REQ_OP_WRITE, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(second));
	KUNIT_EXPECT_TRUE(test, rq_list_empty(&plug.cached_rqs));
	KUNIT_EXPECT_PTR_NE(test, first, second);

	blk_mq_free_request(first);
	blk_mq_free_request(second);
	blk_finish_plug(&plug);
	blk_mq_request_test_exit(test, ctx);
}

static void blk_mq_request_test_hctx(struct kunit *test)
{
	struct blk_mq_request_test *ctx;
	struct request *rq;
	struct request *invalid;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_request_test_init(test, ctx, 4, 1);
	rq = blk_mq_alloc_request_hctx(&ctx->q, REQ_OP_READ,
				       BLK_MQ_REQ_NOWAIT | BLK_MQ_REQ_RESERVED,
				       0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	KUNIT_EXPECT_LT(test, (unsigned int)rq->tag,
			ctx->tags->nr_reserved_tags);
	KUNIT_EXPECT_PTR_EQ(test, rq->mq_hctx, &ctx->hctx);
	blk_mq_free_request(rq);

	invalid = blk_mq_alloc_request_hctx(
		&ctx->q, REQ_OP_READ, BLK_MQ_REQ_NOWAIT | BLK_MQ_REQ_RESERVED,
		1);
	KUNIT_ASSERT_TRUE(test, IS_ERR(invalid));
	KUNIT_EXPECT_EQ(test, -EIO, PTR_ERR(invalid));
	blk_mq_request_test_exit(test, ctx);
}

static void blk_mq_request_test_lifecycle(struct kunit *test)
{
	struct blk_mq_request_test *ctx;
	struct blk_mq_request_test_cb cb;
	struct request *rq;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_request_test_init(test, ctx, 4, 0);
	ctx->q.nr_hw_queues = 2;
	atomic_set(&cb.calls, 0);
	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_READ, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	rq->end_io_data = &cb;

	blk_mq_start_request(rq);
	KUNIT_EXPECT_EQ(test, MQ_RQ_IN_FLIGHT, rq->state);
	KUNIT_EXPECT_PTR_EQ(test, ctx->tags->rqs[rq->tag], rq);

	blk_mq_complete_request(rq);
	KUNIT_EXPECT_EQ(test, MQ_RQ_COMPLETE, rq->state);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&cb.calls));

	__blk_mq_end_request(rq, BLK_STS_OK);
	KUNIT_EXPECT_PTR_EQ(test, rq->mq_hctx, NULL);
	KUNIT_EXPECT_EQ(test, MQ_RQ_IDLE, rq->state);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&rq->ref));
	blk_mq_request_test_exit(test, ctx);
}

static void blk_mq_request_test_end_io(struct kunit *test)
{
	struct blk_mq_request_test *ctx;
	struct blk_mq_request_test_cb cb;
	struct request *rq;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_request_test_init(test, ctx, 4, 0);
	atomic_set(&cb.calls, 0);

	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_READ, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	rq->end_io = blk_mq_request_test_end_io_free;
	rq->end_io_data = &cb;
	blk_mq_end_request(rq, BLK_STS_OK);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&cb.calls));
	KUNIT_EXPECT_PTR_EQ(test, rq->mq_hctx, NULL);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&rq->ref));

	atomic_set(&cb.calls, 0);
	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_READ, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	rq->end_io = blk_mq_request_test_end_io_keep;
	rq->end_io_data = &cb;
	__blk_mq_end_request(rq, BLK_STS_OK);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&cb.calls));
	KUNIT_EXPECT_PTR_EQ(test, rq->mq_hctx, &ctx->hctx);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&rq->ref));

	rq->end_io = NULL;
	blk_mq_free_request(rq);
	KUNIT_EXPECT_PTR_EQ(test, rq->mq_hctx, NULL);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&rq->ref));
	blk_mq_request_test_exit(test, ctx);
}

static void blk_mq_request_test_worker(struct work_struct *work)
{
	struct blk_mq_request_test_worker *worker =
		container_of(work, struct blk_mq_request_test_worker, work);
	unsigned int iteration;

	for (iteration = 0; iteration < REQUEST_TEST_ITERATIONS; iteration++) {
		struct request *rq;

		rq = blk_mq_alloc_request(&worker->ctx->q, REQ_OP_READ,
					  BLK_MQ_REQ_NOWAIT);
		if (IS_ERR(rq)) {
			worker->error = PTR_ERR(rq);
			break;
		}
		rq->end_io_data = &worker->cb;
		blk_mq_start_request(rq);
		blk_mq_complete_request(rq);
		blk_mq_free_request(rq);
	}
	complete(&worker->done);
}

static void blk_mq_request_test_concurrent(struct kunit *test)
{
	struct blk_mq_request_test_worker *workers;
	struct blk_mq_request_test *ctx;
	unsigned int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_request_test_init(test, ctx, 32, 2);
	ctx->q.nr_hw_queues = 2;
	workers = kunit_kcalloc(test, REQUEST_TEST_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	for (index = 0; index < REQUEST_TEST_WORKERS; index++) {
		workers[index].ctx = ctx;
		atomic_set(&workers[index].cb.calls, 0);
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, blk_mq_request_test_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}

	for (index = 0; index < REQUEST_TEST_WORKERS; index++) {
		unsigned long timeout =
			msecs_to_jiffies(REQUEST_TEST_TIMEOUT_MS);
		long completed;

		completed = wait_for_completion_timeout(&workers[index].done,
							timeout);
		KUNIT_ASSERT_TRUE(test, completed);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
		KUNIT_EXPECT_EQ(test, REQUEST_TEST_ITERATIONS,
				atomic_read(&workers[index].cb.calls));
	}
	blk_mq_request_test_exit(test, ctx);
}

#ifdef CONFIG_RUST_BLOCK_MQ_REQUEST_STATE
static noinline_for_stack void
blk_mq_request_test_fail_alloc_batch(struct kunit *test,
				     struct blk_mq_request_test *ctx)
{
	struct blk_plug plug;
	struct request *rq;

	rust_blk_mq_request_state_test_fail_next(
		RUST_BLK_MQ_REQUEST_STATE_TEST_ALLOC);
	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_READ, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_TRUE(test, IS_ERR(rq));
	KUNIT_EXPECT_EQ(test, -EWOULDBLOCK, PTR_ERR(rq));
	KUNIT_EXPECT_EQ(test, 1,
			rust_blk_mq_request_state_test_failure_count());

	blk_start_plug(&plug);
	plug.nr_ios = 2;
	rust_blk_mq_request_state_test_fail_next(
		RUST_BLK_MQ_REQUEST_STATE_TEST_BATCH);
	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_READ, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	KUNIT_EXPECT_EQ(test, 2,
			rust_blk_mq_request_state_test_failure_count());
	blk_mq_free_request(rq);
	blk_finish_plug(&plug);
}

static noinline_for_stack void
blk_mq_request_test_fail_alloc_entry(struct kunit *test,
				     struct blk_mq_request_test *ctx)
{
	struct request *rq;

	rust_blk_mq_request_state_test_fail_next(
		RUST_BLK_MQ_REQUEST_STATE_TEST_CACHE);
	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_READ, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	KUNIT_EXPECT_EQ(test, 3,
			rust_blk_mq_request_state_test_failure_count());
	blk_mq_free_request(rq);

	rust_blk_mq_request_state_test_fail_next(
		RUST_BLK_MQ_REQUEST_STATE_TEST_QUEUE_ENTER);
	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_READ, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_TRUE(test, IS_ERR(rq));
	KUNIT_EXPECT_EQ(test, -EIO, PTR_ERR(rq));
	KUNIT_EXPECT_EQ(test, 4,
			rust_blk_mq_request_state_test_failure_count());
}

static noinline_for_stack void
blk_mq_request_test_fail_tag_late(struct kunit *test,
				  struct blk_mq_request_test *ctx)
{
	struct request *rq;

	rust_blk_mq_request_state_test_fail_next(
		RUST_BLK_MQ_REQUEST_STATE_TEST_TAG);
	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_READ, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_TRUE(test, IS_ERR(rq));
	KUNIT_EXPECT_EQ(test, -EWOULDBLOCK, PTR_ERR(rq));
	KUNIT_EXPECT_EQ(test, 5,
			rust_blk_mq_request_state_test_failure_count());

	rust_blk_mq_request_state_test_fail_next(
		RUST_BLK_MQ_REQUEST_STATE_TEST_LATE_INIT);
	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_READ, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_TRUE(test, IS_ERR(rq));
	KUNIT_EXPECT_EQ(test, -EWOULDBLOCK, PTR_ERR(rq));
	KUNIT_EXPECT_EQ(test, 6,
			rust_blk_mq_request_state_test_failure_count());
}

static noinline_for_stack void
blk_mq_request_test_fail_runtime(struct kunit *test,
				 struct blk_mq_request_test *ctx)
{
	struct request *requests[4];
	struct request *rq;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(requests); index++) {
		requests[index] = blk_mq_alloc_request(&ctx->q, REQ_OP_READ,
						       BLK_MQ_REQ_NOWAIT);
		KUNIT_ASSERT_FALSE(test, IS_ERR(requests[index]));
	}
	for (index = 0; index < ARRAY_SIZE(requests); index++)
		blk_mq_free_request(requests[index]);

	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_READ, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	rust_blk_mq_request_state_test_fail_next(
		RUST_BLK_MQ_REQUEST_STATE_TEST_START);
	blk_mq_start_request(rq);
	KUNIT_EXPECT_EQ(test, MQ_RQ_IDLE, rq->state);
	KUNIT_EXPECT_EQ(test, 7,
			rust_blk_mq_request_state_test_failure_count());
	blk_mq_start_request(rq);
	KUNIT_EXPECT_EQ(test, MQ_RQ_IN_FLIGHT, rq->state);

	ctx->q.nr_hw_queues = 2;
	rust_blk_mq_request_state_test_fail_next(
		RUST_BLK_MQ_REQUEST_STATE_TEST_REMOTE);
	KUNIT_EXPECT_FALSE(test, blk_mq_complete_request_remote(rq));
	KUNIT_EXPECT_EQ(test, MQ_RQ_IN_FLIGHT, rq->state);
	KUNIT_EXPECT_EQ(test, 8,
			rust_blk_mq_request_state_test_failure_count());
	KUNIT_EXPECT_FALSE(test, blk_mq_complete_request_remote(rq));
	KUNIT_EXPECT_EQ(test, MQ_RQ_COMPLETE, rq->state);
	blk_mq_free_request(rq);
}

static noinline_for_stack void
blk_mq_request_test_fail_completion(struct kunit *test,
				    struct blk_mq_request_test *ctx)
{
	struct request *rq;

	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_READ, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	blk_mq_start_request(rq);
	rust_blk_mq_request_state_test_fail_next(
		RUST_BLK_MQ_REQUEST_STATE_TEST_END);
	__blk_mq_end_request(rq, BLK_STS_OK);
	KUNIT_EXPECT_PTR_EQ(test, rq->mq_hctx, &ctx->hctx);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&rq->ref));
	KUNIT_EXPECT_EQ(test, 9,
			rust_blk_mq_request_state_test_failure_count());
	__blk_mq_end_request(rq, BLK_STS_OK);
	KUNIT_EXPECT_PTR_EQ(test, rq->mq_hctx, NULL);

	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_READ, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	blk_mq_start_request(rq);
	rust_blk_mq_request_state_test_fail_next(
		RUST_BLK_MQ_REQUEST_STATE_TEST_FREE);
	blk_mq_free_request(rq);
	KUNIT_EXPECT_PTR_EQ(test, rq->mq_hctx, &ctx->hctx);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&rq->ref));
	KUNIT_EXPECT_EQ(test, 10,
			rust_blk_mq_request_state_test_failure_count());
	blk_mq_free_request(rq);
	KUNIT_EXPECT_PTR_EQ(test, rq->mq_hctx, NULL);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&rq->ref));
}

static void blk_mq_request_test_failure_recovery(struct kunit *test)
{
	struct blk_mq_request_test *ctx;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_request_test_init(test, ctx, 4, 0);
	rust_blk_mq_request_state_test_reset();

	blk_mq_request_test_fail_alloc_batch(test, ctx);
	blk_mq_request_test_fail_alloc_entry(test, ctx);
	blk_mq_request_test_fail_tag_late(test, ctx);
	blk_mq_request_test_fail_runtime(test, ctx);
	blk_mq_request_test_fail_completion(test, ctx);

	rust_blk_mq_request_state_test_reset();
	blk_mq_request_test_exit(test, ctx);
}

static void blk_mq_request_test_trace(struct kunit *test)
{
	static const unsigned int expected[] = {
		RUST_BLK_MQ_REQUEST_STATE_TEST_CACHE,
		RUST_BLK_MQ_REQUEST_STATE_TEST_QUEUE_ENTER,
		RUST_BLK_MQ_REQUEST_STATE_TEST_ALLOC,
		RUST_BLK_MQ_REQUEST_STATE_TEST_TAG,
		RUST_BLK_MQ_REQUEST_STATE_TEST_LATE_INIT,
		RUST_BLK_MQ_REQUEST_STATE_TEST_START,
		RUST_BLK_MQ_REQUEST_STATE_TEST_REMOTE,
		RUST_BLK_MQ_REQUEST_STATE_TEST_FREE,
	};
	struct blk_mq_request_test *ctx;
	struct request *rq;
	unsigned int index;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_request_test_init(test, ctx, 4, 0);
	ctx->q.nr_hw_queues = 2;
	rust_blk_mq_request_state_test_reset();
	rust_blk_mq_request_state_test_capture(true);

	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_READ, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	blk_mq_start_request(rq);
	KUNIT_EXPECT_FALSE(test, blk_mq_complete_request_remote(rq));
	blk_mq_free_request(rq);

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(expected),
			rust_blk_mq_request_state_test_trace_count());
	for (index = 0; index < ARRAY_SIZE(expected); index++)
		KUNIT_EXPECT_EQ(test, expected[index],
				rust_blk_mq_request_state_test_trace_at(index));
	KUNIT_EXPECT_EQ(test, 1,
			rust_blk_mq_request_state_test_count(
				RUST_BLK_MQ_REQUEST_STATE_TEST_ALLOC));
	KUNIT_EXPECT_EQ(test, 1,
			rust_blk_mq_request_state_test_count(
				RUST_BLK_MQ_REQUEST_STATE_TEST_CACHE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_blk_mq_request_state_test_count(
				RUST_BLK_MQ_REQUEST_STATE_TEST_QUEUE_ENTER));
	KUNIT_EXPECT_EQ(test, 1,
			rust_blk_mq_request_state_test_count(
				RUST_BLK_MQ_REQUEST_STATE_TEST_TAG));
	KUNIT_EXPECT_EQ(test, 1,
			rust_blk_mq_request_state_test_count(
				RUST_BLK_MQ_REQUEST_STATE_TEST_LATE_INIT));
	KUNIT_EXPECT_EQ(test, 1,
			rust_blk_mq_request_state_test_count(
				RUST_BLK_MQ_REQUEST_STATE_TEST_START));
	KUNIT_EXPECT_EQ(test, 1,
			rust_blk_mq_request_state_test_count(
				RUST_BLK_MQ_REQUEST_STATE_TEST_REMOTE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_blk_mq_request_state_test_count(
				RUST_BLK_MQ_REQUEST_STATE_TEST_FREE));

	rust_blk_mq_request_state_test_reset();
	blk_mq_request_test_exit(test, ctx);
}
#endif

static struct kunit_case blk_mq_request_state_test_cases[] = {
	KUNIT_CASE(blk_mq_request_test_alloc_free),
	KUNIT_CASE(blk_mq_request_test_cached_batch),
	KUNIT_CASE(blk_mq_request_test_hctx),
	KUNIT_CASE(blk_mq_request_test_lifecycle),
	KUNIT_CASE(blk_mq_request_test_end_io),
	KUNIT_CASE(blk_mq_request_test_concurrent),
#ifdef CONFIG_RUST_BLOCK_MQ_REQUEST_STATE
	KUNIT_CASE(blk_mq_request_test_failure_recovery),
	KUNIT_CASE(blk_mq_request_test_trace),
#endif
	{}
};

static struct kunit_suite blk_mq_request_state_test_suite = {
	.name = "blk_mq_request_state",
	.test_cases = blk_mq_request_state_test_cases,
};

kunit_test_suite(blk_mq_request_state_test_suite);
