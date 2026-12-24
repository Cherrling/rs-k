// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/blk-mq.h>
#include <linux/blkdev.h>
#include <linux/completion.h>
#include <linux/cpumask.h>
#include <linux/jiffies.h>
#include <linux/percpu-refcount.h>
#include <linux/request-timeout-state-rust.h>
#include <linux/rcupdate.h>
#include <linux/sbitmap.h>
#include <linux/srcu.h>
#include <linux/timer.h>
#include <linux/wait.h>
#include <linux/workqueue.h>

#include "../../block/blk.h"
#include "../../block/blk-mq.h"

#define TIMEOUT_TEST_WORKERS 4
#define TIMEOUT_TEST_ITERATIONS 64
#define TIMEOUT_TEST_PROGRESS_MS 30000
#define TIMEOUT_TEST_DELAY_MS 60000

struct request_timeout_test {
	struct request_queue q;
	struct blk_mq_tag_set set;
	struct blk_mq_hw_ctx hctx;
	struct blk_mq_ops ops;
	struct blk_mq_tags *tags;
	struct blk_mq_tags *tag_array[1];
	struct blk_mq_hw_ctx *queue_hw_ctx[1];
	struct request *requests;
	struct completion released;
	atomic_t timeout_calls;
	atomic_t timeout_work_calls;
	atomic_t requeue_work_calls;
	enum blk_eh_timer_return callback_result;
};

struct request_timeout_worker {
	struct work_struct work;
	struct request_timeout_test *fixture;
	struct completion done;
	struct request request;
	int error;
};

static void request_timeout_test_timeout(struct timer_list *timer)
{
}

static void request_timeout_test_timeout_work(struct work_struct *work)
{
	struct request_queue *q =
		container_of(work, struct request_queue, timeout_work);
	struct request_timeout_test *ctx =
		container_of(q, struct request_timeout_test, q);

	atomic_inc(&ctx->timeout_work_calls);
}

static void request_timeout_test_requeue_work(struct work_struct *work)
{
	struct request_queue *q =
		container_of(work, struct request_queue, requeue_work.work);
	struct request_timeout_test *ctx =
		container_of(q, struct request_timeout_test, q);

	atomic_inc(&ctx->requeue_work_calls);
}

static enum blk_eh_timer_return
request_timeout_test_callback(struct request *rq)
{
	struct request_timeout_test *ctx =
		container_of(rq->q, struct request_timeout_test, q);

	atomic_inc(&ctx->timeout_calls);
	return ctx->callback_result;
}

static void request_timeout_test_release(struct percpu_ref *ref)
{
	struct request_queue *q =
		container_of(ref, struct request_queue, q_usage_counter);
	struct request_timeout_test *ctx =
		container_of(q, struct request_timeout_test, q);

	wake_up_all(&q->mq_freeze_wq);
	complete(&ctx->released);
}

static void request_timeout_test_init(struct kunit *test,
				      struct request_timeout_test *ctx,
				      unsigned int nr_tags)
{
	struct request_queue *q = &ctx->q;
	struct blk_mq_hw_ctx *hctx = &ctx->hctx;
	unsigned int index;
	int ret;

	memset(ctx, 0, sizeof(*ctx));
	spin_lock_init(&q->queue_lock);
	spin_lock_init(&q->requeue_lock);
	INIT_LIST_HEAD(&q->requeue_list);
	INIT_LIST_HEAD(&q->flush_list);
	timer_setup(&q->timeout, request_timeout_test_timeout, 0);
	INIT_WORK(&q->timeout_work, request_timeout_test_timeout_work);
	INIT_DELAYED_WORK(&q->requeue_work, request_timeout_test_requeue_work);
	init_waitqueue_head(&q->mq_freeze_wq);
	mutex_init(&q->mq_freeze_lock);
	q->rq_timeout = 30 * HZ;
	q->mq_ops = &ctx->ops;
	ctx->callback_result = BLK_EH_DONE;
	ctx->ops.timeout = request_timeout_test_callback;

	init_completion(&ctx->released);
	ret = percpu_ref_init(&q->q_usage_counter, request_timeout_test_release,
			      PERCPU_REF_INIT_ATOMIC, GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, 0, ret);

	ret = init_srcu_struct(&ctx->set.tags_srcu);
	KUNIT_ASSERT_EQ(test, 0, ret);
	ctx->set.ops = &ctx->ops;
	ctx->set.nr_hw_queues = 1;
	ctx->set.queue_depth = nr_tags;
	ctx->set.numa_node = NUMA_NO_NODE;
	ctx->tags = blk_mq_init_tags(nr_tags, 0, 0, NUMA_NO_NODE);
	KUNIT_ASSERT_NOT_NULL(test, ctx->tags);
	ctx->tag_array[0] = ctx->tags;
	ctx->set.tags = ctx->tag_array;

	ctx->requests = kunit_kcalloc(test, nr_tags, sizeof(*ctx->requests),
				      GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx->requests);
	ctx->tags->static_rqs = kunit_kcalloc(
		test, nr_tags, sizeof(*ctx->tags->static_rqs), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx->tags->static_rqs);
	ctx->tags->rqs = kunit_kcalloc(test, nr_tags, sizeof(*ctx->tags->rqs),
				       GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx->tags->rqs);
	for (index = 0; index < nr_tags; index++) {
		blk_rq_init(q, &ctx->requests[index]);
		ctx->tags->static_rqs[index] = &ctx->requests[index];
	}

	q->nr_hw_queues = 1;
	q->queue_hw_ctx = ctx->queue_hw_ctx;
	ctx->queue_hw_ctx[0] = hctx;
	q->tag_set = &ctx->set;
	hctx->queue = q;
	hctx->tags = ctx->tags;
	hctx->nr_ctx = 1;
	hctx->type = HCTX_TYPE_DEFAULT;
	spin_lock_init(&hctx->lock);
	INIT_LIST_HEAD(&hctx->dispatch);
}

static void request_timeout_test_exit(struct kunit *test,
				      struct request_timeout_test *ctx)
{
	struct request_queue *q = &ctx->q;
	unsigned long timeout = msecs_to_jiffies(TIMEOUT_TEST_PROGRESS_MS);
	long completed;

	timer_shutdown_sync(&q->timeout);
	cancel_work_sync(&q->timeout_work);
	cancel_delayed_work_sync(&q->requeue_work);
	KUNIT_ASSERT_EQ(test, q->mq_freeze_depth, 0);
	percpu_ref_kill(&q->q_usage_counter);
	completed = wait_for_completion_timeout(&ctx->released, timeout);
	KUNIT_ASSERT_TRUE(test, completed);
	KUNIT_ASSERT_TRUE(test, percpu_ref_is_zero(&q->q_usage_counter));
	rcu_barrier();
	percpu_ref_exit(&q->q_usage_counter);
	srcu_barrier(&ctx->set.tags_srcu);
	cleanup_srcu_struct(&ctx->set.tags_srcu);
	blk_mq_free_tags(&ctx->set, ctx->tags);
}

#ifdef CONFIG_RUST_REQUEST_TIMEOUT_STATE

static void request_timeout_test_activate(struct request_timeout_test *ctx,
					  struct request *rq, unsigned int tag,
					  unsigned long deadline,
					  req_flags_t flags)
{
	blk_rq_init(&ctx->q, rq);
	rq->tag = tag;
	rq->mq_hctx = &ctx->hctx;
	rq->timeout = 10 * HZ;
	rq->state = MQ_RQ_IN_FLIGHT;
	rq->rq_flags = flags;
	rq->deadline = deadline;
	atomic_set(&rq->ref, 2);
	ctx->tags->rqs[tag] = rq;
	ctx->tags->static_rqs[tag] = rq;
	sbitmap_set_bit(&ctx->tags->bitmap_tags.sb, tag);
}

static void request_timeout_test_clear_tag(struct request_timeout_test *ctx,
					   unsigned int tag)
{
	sbitmap_clear_bit(&ctx->tags->bitmap_tags.sb, tag);
	ctx->tags->rqs[tag] = NULL;
	ctx->tags->static_rqs[tag] = &ctx->requests[tag];
}

#endif /* CONFIG_RUST_REQUEST_TIMEOUT_STATE */

static void request_timeout_requeue(struct kunit *test)
{
	struct request_timeout_test *ctx;
	struct request *rq;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	request_timeout_test_init(test, ctx, 4);
	rq = &ctx->requests[0];

	blk_rq_init(&ctx->q, rq);
	rq->state = MQ_RQ_IN_FLIGHT;
	rq->rq_flags = RQF_TIMED_OUT;
	blk_mq_requeue_request(rq, false);
	KUNIT_EXPECT_EQ(test, MQ_RQ_IDLE, rq->state);
	KUNIT_EXPECT_FALSE(test, rq->rq_flags & RQF_TIMED_OUT);
	KUNIT_EXPECT_FALSE(test, list_empty(&ctx->q.requeue_list));
	KUNIT_EXPECT_PTR_EQ(test, rq,
			    list_first_entry(&ctx->q.requeue_list,
					     struct request, queuelist));
	list_del_init(&rq->queuelist);
	KUNIT_EXPECT_TRUE(test, list_empty(&ctx->q.requeue_list));

	rq->state = MQ_RQ_COMPLETE;
	rq->rq_flags = RQF_TIMED_OUT;
	blk_mq_requeue_request(rq, false);
	KUNIT_EXPECT_EQ(test, MQ_RQ_IDLE, rq->state);
	KUNIT_EXPECT_FALSE(test, rq->rq_flags & RQF_TIMED_OUT);
	list_del_init(&rq->queuelist);
	request_timeout_test_exit(test, ctx);
}

static void request_timeout_requeue_kick(struct kunit *test)
{
	struct request_timeout_test *ctx;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	request_timeout_test_init(test, ctx, 4);

	blk_mq_kick_requeue_list(&ctx->q);
	flush_delayed_work(&ctx->q.requeue_work);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->requeue_work_calls));

	blk_mq_delay_kick_requeue_list(&ctx->q, TIMEOUT_TEST_DELAY_MS);
	KUNIT_EXPECT_TRUE(test, delayed_work_pending(&ctx->q.requeue_work));
	cancel_delayed_work_sync(&ctx->q.requeue_work);
	KUNIT_EXPECT_FALSE(test, delayed_work_pending(&ctx->q.requeue_work));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->requeue_work_calls));
	request_timeout_test_exit(test, ctx);
}

static void request_timeout_timer(struct kunit *test)
{
	struct request_timeout_test *ctx;
	struct request *rq;
	unsigned long mask;
	unsigned long before;
	unsigned long after;
	unsigned long capped;
	unsigned long early;
	unsigned long expiry;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	request_timeout_test_init(test, ctx, 4);
	rq = &ctx->requests[0];
	rq->timeout = 0;
	rq->rq_flags = RQF_TIMED_OUT;
	rq->deadline = 0;
	KUNIT_EXPECT_FALSE(test, timer_pending(&ctx->q.timeout));

	blk_add_timer(rq);
	KUNIT_EXPECT_EQ(test, 30 * HZ, rq->timeout);
	KUNIT_EXPECT_FALSE(test, rq->rq_flags & RQF_TIMED_OUT);
	KUNIT_EXPECT_TRUE(test, time_after(rq->deadline, jiffies));
	KUNIT_EXPECT_TRUE(test, timer_pending(&ctx->q.timeout));
	KUNIT_EXPECT_TRUE(test, time_after(ctx->q.timeout.expires, jiffies));

	early = jiffies + HZ;
	KUNIT_EXPECT_EQ(test, early, blk_rq_timeout(early));
	mask = roundup_pow_of_two(HZ) - 1;
	before = jiffies;
	capped = blk_rq_timeout(before + BLK_MAX_TIMEOUT + 10 * HZ);
	after = jiffies;
	expiry = (before + BLK_MAX_TIMEOUT + mask) + 1;
	KUNIT_EXPECT_FALSE(test, time_before(capped, expiry));
	expiry = (after + BLK_MAX_TIMEOUT + mask) + 1;
	KUNIT_EXPECT_FALSE(test, time_after(capped, expiry));

	timer_delete_sync(&ctx->q.timeout);
	KUNIT_EXPECT_FALSE(test, timer_pending(&ctx->q.timeout));
	request_timeout_test_exit(test, ctx);
}

static void request_timeout_abort(struct kunit *test)
{
	struct request_timeout_test *ctx;
	struct request *rq;
	unsigned long before;
	unsigned long after;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	request_timeout_test_init(test, ctx, 4);
	rq = &ctx->requests[0];
	rq->deadline = jiffies + 10 * HZ;

	before = jiffies;
	blk_abort_request(rq);
	after = jiffies;
	KUNIT_EXPECT_TRUE(test, time_after_eq(rq->deadline, before));
	KUNIT_EXPECT_TRUE(test, time_before_eq(rq->deadline, after));
	flush_work(&ctx->q.timeout_work);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->timeout_work_calls));
	request_timeout_test_exit(test, ctx);
}

static void request_timeout_worker(struct work_struct *work)
{
	struct request_timeout_worker *worker =
		container_of(work, struct request_timeout_worker, work);
	struct request_timeout_test *ctx = worker->fixture;
	struct request *rq = &worker->request;
	unsigned long flags;
	unsigned int iteration;

	for (iteration = 0; iteration < TIMEOUT_TEST_ITERATIONS; iteration++) {
		rq->state = MQ_RQ_IN_FLIGHT;
		rq->rq_flags = RQF_TIMED_OUT;
		blk_mq_requeue_request(rq, false);
		spin_lock_irqsave(&ctx->q.requeue_lock, flags);
		if (list_empty(&ctx->q.requeue_list)) {
			worker->error = -EIO;
			spin_unlock_irqrestore(&ctx->q.requeue_lock, flags);
			break;
		}
		list_del_init(&rq->queuelist);
		spin_unlock_irqrestore(&ctx->q.requeue_lock, flags);
		if (rq->state != MQ_RQ_IDLE || (rq->rq_flags & RQF_TIMED_OUT)) {
			worker->error = -EINVAL;
			break;
		}
	}
	complete(&worker->done);
}

static void request_timeout_concurrent(struct kunit *test)
{
	struct request_timeout_test *ctx;
	struct request_timeout_worker *workers;
	unsigned long timeout = msecs_to_jiffies(TIMEOUT_TEST_PROGRESS_MS);
	long completed;
	unsigned int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	request_timeout_test_init(test, ctx, 4);
	workers = kunit_kcalloc(test, TIMEOUT_TEST_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	for (index = 0; index < TIMEOUT_TEST_WORKERS; index++) {
		workers[index].fixture = ctx;
		init_completion(&workers[index].done);
		blk_rq_init(&ctx->q, &workers[index].request);
		INIT_WORK(&workers[index].work, request_timeout_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}
	for (index = 0; index < TIMEOUT_TEST_WORKERS; index++) {
		completed = wait_for_completion_timeout(&workers[index].done,
							timeout);
		KUNIT_ASSERT_TRUE(test, completed);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
	}
	KUNIT_EXPECT_TRUE(test, list_empty(&ctx->q.requeue_list));
	request_timeout_test_exit(test, ctx);
}

#ifdef CONFIG_RUST_REQUEST_TIMEOUT_STATE

static void request_timeout_requeue_work(struct kunit *test)
{
	struct request_timeout_test *ctx;
	struct request *prepared;
	struct request *flush;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	request_timeout_test_init(test, ctx, 4);
	prepared = &ctx->requests[0];
	flush = &ctx->requests[1];
	set_bit(BLK_MQ_S_STOPPED, &ctx->hctx.state);

	prepared->mq_hctx = &ctx->hctx;
	prepared->rq_flags |= RQF_DONTPREP;
	list_add_tail(&prepared->queuelist, &ctx->q.requeue_list);
	flush->mq_hctx = &ctx->hctx;
	flush->cmd_flags = REQ_OP_FLUSH;
	list_add_tail(&flush->queuelist, &ctx->q.flush_list);

	blk_mq_requeue_work(&ctx->q.requeue_work.work);
	KUNIT_EXPECT_TRUE(test, list_empty(&ctx->q.requeue_list));
	KUNIT_EXPECT_TRUE(test, list_empty(&ctx->q.flush_list));
	KUNIT_EXPECT_PTR_EQ(test, flush,
			    list_first_entry(&ctx->hctx.dispatch,
					     struct request, queuelist));
	KUNIT_EXPECT_PTR_EQ(test, prepared,
			    list_last_entry(&ctx->hctx.dispatch, struct request,
					    queuelist));
	list_del_init(&prepared->queuelist);
	list_del_init(&flush->queuelist);
	request_timeout_test_exit(test, ctx);
}

static void request_timeout_callbacks(struct kunit *test)
{
	struct request_timeout_test *ctx;
	struct request *rq;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	request_timeout_test_init(test, ctx, 4);
	rq = &ctx->requests[0];

	ctx->callback_result = BLK_EH_DONE;
	request_timeout_test_activate(ctx, rq, 0, jiffies - HZ, 0);
	blk_mq_timeout_work(&ctx->q.timeout_work);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->timeout_calls));
	KUNIT_EXPECT_TRUE(test, rq->rq_flags & RQF_TIMED_OUT);
	KUNIT_EXPECT_FALSE(test, timer_pending(&ctx->q.timeout));
	request_timeout_test_clear_tag(ctx, 0);

	ctx->callback_result = BLK_EH_RESET_TIMER;
	request_timeout_test_activate(ctx, rq, 0, jiffies - HZ, 0);
	blk_mq_timeout_work(&ctx->q.timeout_work);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->timeout_calls));
	KUNIT_EXPECT_FALSE(test, rq->rq_flags & RQF_TIMED_OUT);
	KUNIT_EXPECT_TRUE(test, time_after(rq->deadline, jiffies));
	KUNIT_EXPECT_TRUE(test, timer_pending(&ctx->q.timeout));
	timer_delete_sync(&ctx->q.timeout);
	request_timeout_test_clear_tag(ctx, 0);

	ctx->ops.timeout = NULL;
	request_timeout_test_activate(ctx, rq, 0, jiffies - HZ, 0);
	blk_mq_timeout_work(&ctx->q.timeout_work);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->timeout_calls));
	KUNIT_EXPECT_FALSE(test, rq->rq_flags & RQF_TIMED_OUT);
	KUNIT_EXPECT_TRUE(test, timer_pending(&ctx->q.timeout));
	timer_delete_sync(&ctx->q.timeout);
	request_timeout_test_clear_tag(ctx, 0);

	ctx->ops.timeout = request_timeout_test_callback;
	request_timeout_test_activate(ctx, rq, 0, jiffies + 5 * HZ, 0);
	blk_mq_timeout_work(&ctx->q.timeout_work);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->timeout_calls));
	KUNIT_EXPECT_TRUE(test, timer_pending(&ctx->q.timeout));
	KUNIT_EXPECT_EQ(test, rq->deadline, ctx->q.timeout.expires);
	timer_delete_sync(&ctx->q.timeout);
	request_timeout_test_clear_tag(ctx, 0);

	request_timeout_test_activate(ctx, rq, 0, jiffies - HZ, RQF_TIMED_OUT);
	blk_mq_timeout_work(&ctx->q.timeout_work);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->timeout_calls));
	KUNIT_EXPECT_FALSE(test, timer_pending(&ctx->q.timeout));
	request_timeout_test_clear_tag(ctx, 0);
	request_timeout_test_exit(test, ctx);
}

static void request_timeout_expiry(struct kunit *test)
{
	struct request_timeout_test *ctx;
	struct blk_expired_data expired;
	struct request *first;
	struct request *second;
	unsigned long deadline;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	request_timeout_test_init(test, ctx, 4);
	first = &ctx->requests[0];
	second = &ctx->requests[1];
	blk_rq_init(&ctx->q, first);
	blk_rq_init(&ctx->q, second);
	memset(&expired, 0, sizeof(expired));
	expired.timeout_start = jiffies;

	KUNIT_EXPECT_FALSE(test, blk_mq_req_expired(first, &expired));
	first->state = MQ_RQ_IN_FLIGHT;
	first->rq_flags = RQF_TIMED_OUT;
	KUNIT_EXPECT_FALSE(test, blk_mq_req_expired(first, &expired));

	first->rq_flags = 0;
	deadline = jiffies + 8 * HZ;
	first->deadline = deadline;
	KUNIT_EXPECT_FALSE(test, blk_mq_req_expired(first, &expired));
	KUNIT_EXPECT_EQ(test, deadline, expired.next);
	second->state = MQ_RQ_IN_FLIGHT;
	second->deadline = jiffies + 4 * HZ;
	KUNIT_EXPECT_FALSE(test, blk_mq_req_expired(second, &expired));
	KUNIT_EXPECT_EQ(test, second->deadline, expired.next);
	first->deadline = jiffies - HZ;
	KUNIT_EXPECT_TRUE(test, blk_mq_req_expired(first, &expired));

	expired.has_timedout_rq = false;
	KUNIT_EXPECT_FALSE(test, blk_mq_check_expired(first, &expired));
	KUNIT_EXPECT_TRUE(test, expired.has_timedout_rq);

	ctx->callback_result = BLK_EH_DONE;
	KUNIT_EXPECT_TRUE(test, blk_mq_handle_expired(first, &expired));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->timeout_calls));
	KUNIT_EXPECT_TRUE(test, first->rq_flags & RQF_TIMED_OUT);
	request_timeout_test_exit(test, ctx);
}

static void request_timeout_failure_recovery(struct kunit *test)
{
	struct request_timeout_test *ctx;
	struct blk_expired_data expired;
	struct request *rq;
	unsigned long old_deadline;
	unsigned long flags;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	request_timeout_test_init(test, ctx, 4);
	rq = &ctx->requests[0];
	rust_request_timeout_state_test_reset();

	blk_rq_init(&ctx->q, rq);
	rq->state = MQ_RQ_IN_FLIGHT;
	rq->rq_flags = RQF_TIMED_OUT;
	rust_request_timeout_state_test_fail_next(
		RUST_REQUEST_TIMEOUT_TEST_REQUEUE_RESET);
	blk_mq_requeue_request(rq, false);
	KUNIT_EXPECT_EQ(test, MQ_RQ_IN_FLIGHT, rq->state);
	KUNIT_EXPECT_TRUE(test, rq->rq_flags & RQF_TIMED_OUT);
	KUNIT_EXPECT_TRUE(test, list_empty(&ctx->q.requeue_list));

	blk_rq_init(&ctx->q, rq);
	rq->state = MQ_RQ_IN_FLIGHT;
	rq->rq_flags = RQF_TIMED_OUT;
	rust_request_timeout_state_test_fail_next(
		RUST_REQUEST_TIMEOUT_TEST_REQUEUE_ENQUEUE);
	blk_mq_requeue_request(rq, false);
	KUNIT_EXPECT_EQ(test, MQ_RQ_IDLE, rq->state);
	KUNIT_EXPECT_TRUE(test, list_empty(&ctx->q.requeue_list));

	blk_rq_init(&ctx->q, rq);
	rq->state = MQ_RQ_IN_FLIGHT;
	rq->rq_flags = RQF_TIMED_OUT;
	rust_request_timeout_state_test_fail_next(
		RUST_REQUEST_TIMEOUT_TEST_REQUEUE_KICK);
	blk_mq_requeue_request(rq, true);
	KUNIT_EXPECT_FALSE(test, list_empty(&ctx->q.requeue_list));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->requeue_work_calls));
	spin_lock_irqsave(&ctx->q.requeue_lock, flags);
	list_del_init(&rq->queuelist);
	spin_unlock_irqrestore(&ctx->q.requeue_lock, flags);

	rq->mq_hctx = &ctx->hctx;
	rq->rq_flags |= RQF_DONTPREP;
	list_add_tail(&rq->queuelist, &ctx->q.requeue_list);
	rust_request_timeout_state_test_fail_next(
		RUST_REQUEST_TIMEOUT_TEST_REQUEUE_WORK);
	blk_mq_requeue_work(&ctx->q.requeue_work.work);
	KUNIT_EXPECT_FALSE(test, list_empty(&ctx->q.requeue_list));
	list_del_init(&rq->queuelist);

	blk_rq_init(&ctx->q, rq);
	rq->state = MQ_RQ_IN_FLIGHT;
	rq->deadline = jiffies - HZ;
	rust_request_timeout_state_test_fail_next(
		RUST_REQUEST_TIMEOUT_TEST_TIMEOUT_CALLBACK);
	blk_mq_rq_timed_out(rq);
	KUNIT_EXPECT_TRUE(test, rq->rq_flags & RQF_TIMED_OUT);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->timeout_calls));

	blk_rq_init(&ctx->q, rq);
	rq->timeout = 0;
	rq->rq_flags = RQF_TIMED_OUT;
	rq->deadline = 123;
	rust_request_timeout_state_test_fail_next(
		RUST_REQUEST_TIMEOUT_TEST_TIMER_RESET);
	blk_add_timer(rq);
	KUNIT_EXPECT_EQ(test, 0, rq->timeout);
	KUNIT_EXPECT_TRUE(test, rq->rq_flags & RQF_TIMED_OUT);
	KUNIT_EXPECT_EQ(test, 123, rq->deadline);
	KUNIT_EXPECT_FALSE(test, timer_pending(&ctx->q.timeout));

	old_deadline = jiffies + 10 * HZ;
	rq->deadline = old_deadline;
	rust_request_timeout_state_test_fail_next(
		RUST_REQUEST_TIMEOUT_TEST_ABORT);
	blk_abort_request(rq);
	KUNIT_EXPECT_EQ(test, old_deadline, rq->deadline);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->timeout_work_calls));

	memset(&expired, 0, sizeof(expired));
	expired.timeout_start = jiffies;
	expired.next = 123;
	rq->state = MQ_RQ_IN_FLIGHT;
	rq->rq_flags = 0;
	rq->deadline = jiffies - HZ;
	rust_request_timeout_state_test_fail_next(
		RUST_REQUEST_TIMEOUT_TEST_EXPIRY_CHECK);
	KUNIT_EXPECT_FALSE(test, blk_mq_req_expired(rq, &expired));
	KUNIT_EXPECT_EQ(test, 123, expired.next);

	request_timeout_test_activate(ctx, rq, 0, jiffies - HZ, 0);
	rust_request_timeout_state_test_fail_next(
		RUST_REQUEST_TIMEOUT_TEST_TIMEOUT_SCAN);
	blk_mq_timeout_work(&ctx->q.timeout_work);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->timeout_calls));
	KUNIT_EXPECT_FALSE(test, timer_pending(&ctx->q.timeout));
	request_timeout_test_clear_tag(ctx, 0);

	request_timeout_test_activate(ctx, rq, 0, jiffies + 10 * HZ, 0);
	rust_request_timeout_state_test_fail_next(
		RUST_REQUEST_TIMEOUT_TEST_TIMEOUT_RESCHEDULE);
	blk_mq_timeout_work(&ctx->q.timeout_work);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->timeout_calls));
	KUNIT_EXPECT_FALSE(test, timer_pending(&ctx->q.timeout));
	KUNIT_EXPECT_EQ(test, 10,
			rust_request_timeout_state_test_failure_count());

	blk_mq_timeout_work(&ctx->q.timeout_work);
	KUNIT_EXPECT_TRUE(test, timer_pending(&ctx->q.timeout));
	request_timeout_test_clear_tag(ctx, 0);
	blk_rq_init(&ctx->q, rq);
	rq->state = MQ_RQ_IN_FLIGHT;
	blk_mq_requeue_request(rq, false);
	KUNIT_EXPECT_FALSE(test, list_empty(&ctx->q.requeue_list));
	list_del_init(&rq->queuelist);
	rust_request_timeout_state_test_reset();
	request_timeout_test_exit(test, ctx);
}

static void request_timeout_trace(struct kunit *test)
{
	unsigned int expected[10] = {
		RUST_REQUEST_TIMEOUT_TEST_REQUEUE_RESET,
		RUST_REQUEST_TIMEOUT_TEST_REQUEUE_ENQUEUE,
		RUST_REQUEST_TIMEOUT_TEST_REQUEUE_KICK,
		RUST_REQUEST_TIMEOUT_TEST_REQUEUE_WORK,
		RUST_REQUEST_TIMEOUT_TEST_TIMEOUT_CALLBACK,
		RUST_REQUEST_TIMEOUT_TEST_TIMER_RESET,
		RUST_REQUEST_TIMEOUT_TEST_ABORT,
		RUST_REQUEST_TIMEOUT_TEST_EXPIRY_CHECK,
		RUST_REQUEST_TIMEOUT_TEST_TIMEOUT_SCAN,
		RUST_REQUEST_TIMEOUT_TEST_TIMEOUT_RESCHEDULE,
	};
	struct request_timeout_test *ctx;
	struct blk_expired_data expired;
	struct request *rq;
	unsigned int index;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	request_timeout_test_init(test, ctx, 4);
	rq = &ctx->requests[0];
	set_bit(BLK_MQ_S_STOPPED, &ctx->hctx.state);
	rust_request_timeout_state_test_reset();
	rust_request_timeout_state_test_capture(true);

	blk_rq_init(&ctx->q, rq);
	rq->state = MQ_RQ_IN_FLIGHT;
	blk_mq_requeue_request(rq, true);
	spin_lock_irq(&ctx->q.requeue_lock);
	list_del_init(&rq->queuelist);
	spin_unlock_irq(&ctx->q.requeue_lock);
	cancel_delayed_work_sync(&ctx->q.requeue_work);

	blk_mq_requeue_work(&ctx->q.requeue_work.work);
	ctx->callback_result = BLK_EH_DONE;
	blk_rq_init(&ctx->q, rq);
	rq->state = MQ_RQ_IN_FLIGHT;
	rq->deadline = jiffies - HZ;
	blk_mq_rq_timed_out(rq);
	blk_add_timer(rq);
	blk_abort_request(rq);
	cancel_work_sync(&ctx->q.timeout_work);

	memset(&expired, 0, sizeof(expired));
	expired.timeout_start = jiffies;
	rq->deadline = jiffies - HZ;
	KUNIT_EXPECT_TRUE(test, blk_mq_req_expired(rq, &expired));
	request_timeout_test_clear_tag(ctx, 0);
	blk_mq_timeout_work(&ctx->q.timeout_work);

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(expected),
			rust_request_timeout_state_test_trace_count());
	for (index = 0; index < ARRAY_SIZE(expected); index++) {
		KUNIT_EXPECT_EQ(
			test, expected[index],
			rust_request_timeout_state_test_trace_at(index));
		KUNIT_EXPECT_EQ(test, 1,
				rust_request_timeout_state_test_count(index));
	}
	rust_request_timeout_state_test_reset();
	request_timeout_test_exit(test, ctx);
}

#endif /* CONFIG_RUST_REQUEST_TIMEOUT_STATE */

static struct kunit_case request_timeout_state_test_cases[] = {
	KUNIT_CASE(request_timeout_requeue),
	KUNIT_CASE(request_timeout_requeue_kick),
	KUNIT_CASE(request_timeout_timer),
	KUNIT_CASE(request_timeout_abort),
	KUNIT_CASE(request_timeout_concurrent),
#ifdef CONFIG_RUST_REQUEST_TIMEOUT_STATE
	KUNIT_CASE(request_timeout_requeue_work),
	KUNIT_CASE(request_timeout_callbacks),
	KUNIT_CASE(request_timeout_expiry),
	KUNIT_CASE(request_timeout_failure_recovery),
	KUNIT_CASE(request_timeout_trace),
#endif
	{}
};

static struct kunit_suite request_timeout_state_test_suite = {
	.name = "blk_mq_request_timeout_state",
	.test_cases = request_timeout_state_test_cases,
};

kunit_test_suite(request_timeout_state_test_suite);
