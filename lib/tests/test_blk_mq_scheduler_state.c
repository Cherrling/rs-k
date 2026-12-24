// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/blk-mq.h>
#include <linux/blk-mq-scheduler-state-rust.h>
#include <linux/blkdev.h>
#include <linux/completion.h>
#include <linux/cpumask.h>
#include <linux/jiffies.h>
#include <linux/lockdep.h>
#include <linux/mutex.h>
#include <linux/percpu-refcount.h>
#include <linux/percpu.h>
#include <linux/rcupdate.h>
#include <linux/sbitmap.h>
#include <linux/srcu.h>
#include <linux/slab.h>
#include <linux/timer.h>
#include <linux/wait.h>
#include <linux/workqueue.h>
#include <linux/xarray.h>

#include "../../block/blk-mq-sched.h"
#include "../../block/blk.h"

#define SCHEDULER_TEST_WORKERS 4
#define SCHEDULER_TEST_ITERATIONS 64
#define SCHEDULER_TEST_TIMEOUT_MS 30000
#define SCHEDULER_TEST_BUDGET_TOKEN 17
#define SCHEDULER_TEST_DATA_NORMAL 1
#define SCHEDULER_TEST_DATA_NULL 2
#define SCHEDULER_TEST_DATA_ERROR 3

struct blk_mq_scheduler_test {
	struct request_queue q;
	struct blk_mq_tag_set set;
	struct blk_mq_hw_ctx hctxs[2];
	struct blk_mq_hw_ctx *queue_hw_ctx[2];
	struct blk_mq_ctx **hctx_ctxs[2];
	struct blk_mq_tags *tags[2];
	struct blk_mq_tags **set_tags;
	struct blk_mq_ops ops;
	struct elevator_queue elevator;
	struct elevator_type type;
	struct completion released;
	struct request *dispatch_requests[2];
	unsigned int nr_dispatch_requests;
	unsigned int dispatch_index;
	bool has_work;
	bool bio_merge_result;
	bool budget_enabled;
	int budget_token;
	atomic_t issued;
	atomic_t has_work_calls;
	atomic_t dispatch_calls;
	atomic_t bio_merge_calls;
	atomic_t get_budget_calls;
	atomic_t put_budget_calls;
	atomic_t set_token_calls;
	atomic_t token_errors;
};

struct blk_mq_scheduler_worker {
	struct work_struct work;
	struct blk_mq_scheduler_test *fixture;
	struct completion done;
	struct request merge_request;
	struct bio bio;
	int error;
};

struct blk_mq_scheduler_merge_pair {
	struct request first;
	struct request next;
	struct bio first_bio;
	struct bio next_bio;
	struct list_head free;
};

struct blk_mq_scheduler_resource_data {
	struct blk_mq_scheduler_resource_test *test;
};

struct blk_mq_scheduler_resource_test {
	struct request_queue queues[2];
	struct blk_mq_tag_set set;
	struct blk_mq_ops ops;
	struct blk_mq_hw_ctx hctxs[2][2];
	struct blk_mq_hw_ctx *queue_hw_ctx[2][2];
	struct elevator_type type;
	struct elevator_queue synthetic[2];
	unsigned int nr_queues;
	unsigned int nr_hw_queues;
	unsigned int alloc_mode;
	unsigned int fail_init_hctx_index;
	bool fail_init_sched;
	bool arm_res_batch_failure;
	atomic_t init_sched_calls;
	atomic_t init_hctx_calls;
	atomic_t exit_hctx_calls;
	atomic_t exit_sched_calls;
	atomic_t alloc_data_calls;
	atomic_t free_data_calls;
	atomic_t init_request_calls;
	atomic_t exit_request_calls;
};

static void blk_mq_scheduler_test_timeout(struct timer_list *timer)
{
}

static void blk_mq_scheduler_test_run_work(struct work_struct *work)
{
}

static void blk_mq_scheduler_test_release(struct percpu_ref *ref)
{
	struct request_queue *q =
		container_of(ref, struct request_queue, q_usage_counter);
	struct blk_mq_scheduler_test *ctx =
		container_of(q, struct blk_mq_scheduler_test, q);

	wake_up_all(&q->mq_freeze_wq);
	complete(&ctx->released);
}

static blk_status_t
blk_mq_scheduler_test_queue_rq(struct blk_mq_hw_ctx *hctx,
			       const struct blk_mq_queue_data *bd)
{
	struct blk_mq_scheduler_test *ctx =
		container_of(hctx->queue, struct blk_mq_scheduler_test, q);

	blk_mq_start_request(bd->rq);
	atomic_inc(&ctx->issued);
	if (ctx->budget_enabled && ctx->ops.put_budget)
		ctx->ops.put_budget(hctx->queue, ctx->budget_token);
	return BLK_STS_OK;
}

static int blk_mq_scheduler_test_get_budget(struct request_queue *q)
{
	struct blk_mq_scheduler_test *ctx =
		container_of(q, struct blk_mq_scheduler_test, q);

	atomic_inc(&ctx->get_budget_calls);
	ctx->budget_token = SCHEDULER_TEST_BUDGET_TOKEN;
	return ctx->budget_token;
}

static void blk_mq_scheduler_test_put_budget(struct request_queue *q, int token)
{
	struct blk_mq_scheduler_test *ctx =
		container_of(q, struct blk_mq_scheduler_test, q);

	if (token != SCHEDULER_TEST_BUDGET_TOKEN)
		atomic_inc(&ctx->token_errors);
	atomic_inc(&ctx->put_budget_calls);
}

static void blk_mq_scheduler_test_set_token(struct request *rq, int token)
{
	struct blk_mq_scheduler_test *ctx =
		container_of(rq->q, struct blk_mq_scheduler_test, q);

	ctx->budget_token = token;
	atomic_inc(&ctx->set_token_calls);
}

static bool blk_mq_scheduler_test_has_work(struct blk_mq_hw_ctx *hctx)
{
	struct blk_mq_scheduler_test *ctx =
		container_of(hctx->queue, struct blk_mq_scheduler_test, q);

	atomic_inc(&ctx->has_work_calls);
	return ctx->has_work && ctx->dispatch_index < ctx->nr_dispatch_requests;
}

static struct request *
blk_mq_scheduler_test_dispatch_request(struct blk_mq_hw_ctx *hctx)
{
	struct blk_mq_scheduler_test *ctx =
		container_of(hctx->queue, struct blk_mq_scheduler_test, q);
	unsigned int index;

	atomic_inc(&ctx->dispatch_calls);
	index = ctx->dispatch_index;
	if (index >= ctx->nr_dispatch_requests)
		return NULL;
	ctx->dispatch_index++;
	return ctx->dispatch_requests[index];
}

static bool blk_mq_scheduler_test_bio_merge(struct request_queue *q,
					    struct bio *bio,
					    unsigned int nr_segs)
{
	struct blk_mq_scheduler_test *ctx =
		container_of(q, struct blk_mq_scheduler_test, q);

	atomic_inc(&ctx->bio_merge_calls);
	return ctx->bio_merge_result;
}

static void blk_mq_scheduler_test_finish_request(struct request *rq)
{
}

static void blk_mq_scheduler_test_init(struct kunit *test,
				       struct blk_mq_scheduler_test *ctx,
				       unsigned int nr_hw_queues,
				       unsigned int nr_tags)
{
	struct request_queue *q = &ctx->q;
	unsigned int cpu;
	unsigned int type;
	unsigned int index;
	unsigned int hctx_index;
	int ret;

#ifdef CONFIG_LOCKDEP
	static struct lock_class_key io_key;
	static struct lock_class_key queue_key;
#endif

	memset(ctx, 0, sizeof(*ctx));
	init_waitqueue_head(&q->mq_freeze_wq);
	mutex_init(&q->mq_freeze_lock);
	mutex_init(&q->debugfs_mutex);
	spin_lock_init(&q->queue_lock);
	atomic_set(&q->pm_only, 0);
	init_completion(&ctx->released);
	ret = percpu_ref_init(&q->q_usage_counter,
			      blk_mq_scheduler_test_release,
			      PERCPU_REF_INIT_ATOMIC, GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, 0, ret);

#ifdef CONFIG_LOCKDEP
	lockdep_init_map(&q->io_lockdep_map, "blk_mq_scheduler_test_io",
			 &io_key, 0);
	lockdep_init_map(&q->q_lockdep_map, "blk_mq_scheduler_test_queue",
			 &queue_key, 0);
#endif

	timer_setup(&q->timeout, blk_mq_scheduler_test_timeout, 0);
	q->rq_timeout = 60 * HZ;
	q->nr_hw_queues = nr_hw_queues;
	q->nr_requests = nr_tags;
	q->tag_set = &ctx->set;
	q->mq_ops = &ctx->ops;
	q->queue_hw_ctx = ctx->queue_hw_ctx;

	ctx->set.ops = &ctx->ops;
	ctx->set.nr_maps = 1;
	ctx->set.map[0].queue_offset = 0;
	ctx->set.map[0].nr_queues = nr_hw_queues;
	ctx->set.nr_hw_queues = nr_hw_queues;
	ctx->set.queue_depth = nr_tags;
	ctx->set.numa_node = NUMA_NO_NODE;
	ctx->set.map[0].mq_map = kunit_kcalloc(
		test, nr_cpu_ids, sizeof(*ctx->set.map[0].mq_map), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx->set.map[0].mq_map);
	for (cpu = 0; cpu < nr_cpu_ids; cpu++)
		ctx->set.map[0].mq_map[cpu] = cpu % nr_hw_queues;
	mutex_init(&ctx->set.tag_list_lock);
	INIT_LIST_HEAD(&ctx->set.tag_list);
	init_rwsem(&ctx->set.update_nr_hwq_lock);
	ret = init_srcu_struct(&ctx->set.tags_srcu);
	KUNIT_ASSERT_EQ(test, 0, ret);
	ctx->set_tags = kunit_kcalloc(test, nr_hw_queues,
				      sizeof(*ctx->set_tags), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx->set_tags);
	ctx->set.tags = ctx->set_tags;

	ctx->ops.queue_rq = blk_mq_scheduler_test_queue_rq;

	q->queue_ctx = alloc_percpu(struct blk_mq_ctx);
	KUNIT_ASSERT_NOT_NULL(test, q->queue_ctx);

	index = 0;
	for_each_possible_cpu(cpu) {
		struct blk_mq_ctx *queue_ctx = per_cpu_ptr(q->queue_ctx, cpu);

		memset(queue_ctx, 0, sizeof(*queue_ctx));
		queue_ctx->cpu = cpu;
		queue_ctx->queue = q;
		spin_lock_init(&queue_ctx->lock);
		for (type = 0; type < HCTX_MAX_TYPES; type++) {
			INIT_LIST_HEAD(&queue_ctx->rq_lists[type]);
			queue_ctx->hctxs[type] = &ctx->hctxs[0];
			queue_ctx->index_hw[type] = index;
		}
		index++;
	}
	KUNIT_ASSERT_GT(test, index, 0);

	for (hctx_index = 0; hctx_index < nr_hw_queues; hctx_index++) {
		struct blk_mq_hw_ctx *hctx = &ctx->hctxs[hctx_index];
		struct request *requests;

		hctx->queue = q;
		hctx->type = HCTX_TYPE_DEFAULT;
		hctx->flags = 0;
		hctx->queue_num = hctx_index;
		spin_lock_init(&hctx->lock);
		spin_lock_init(&hctx->dispatch_wait_lock);
		INIT_LIST_HEAD(&hctx->dispatch);
		INIT_LIST_HEAD(&hctx->dispatch_wait.entry);
		INIT_DELAYED_WORK(&hctx->run_work,
				  blk_mq_scheduler_test_run_work);
		atomic_set(&hctx->wait_index, 0);
		hctx->ctxs = kunit_kcalloc(test, index, sizeof(*hctx->ctxs),
					   GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, hctx->ctxs);
		ctx->hctx_ctxs[hctx_index] = hctx->ctxs;

		index = 0;
		for_each_possible_cpu(cpu) {
			hctx->ctxs[index++] = per_cpu_ptr(q->queue_ctx, cpu);
		}
		hctx->nr_ctx = index;
		ret = sbitmap_init_node(&hctx->ctx_map, index, ilog2(8),
					GFP_KERNEL, NUMA_NO_NODE, false, false);
		KUNIT_ASSERT_EQ(test, 0, ret);
		KUNIT_ASSERT_TRUE(test, alloc_cpumask_var(&hctx->cpumask,
							  GFP_KERNEL));
		cpumask_clear(hctx->cpumask);
		cpumask_set_cpu(0, hctx->cpumask);

		ctx->tags[hctx_index] =
			blk_mq_init_tags(nr_tags, 0, 0, NUMA_NO_NODE);
		KUNIT_ASSERT_NOT_NULL(test, ctx->tags[hctx_index]);
		requests = kunit_kcalloc(test, nr_tags, sizeof(*requests),
					 GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, requests);
		ctx->tags[hctx_index]->static_rqs = kunit_kcalloc(
			test, nr_tags,
			sizeof(*ctx->tags[hctx_index]->static_rqs), GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, ctx->tags[hctx_index]->static_rqs);
		ctx->tags[hctx_index]->rqs = kunit_kcalloc(
			test, nr_tags, sizeof(*ctx->tags[hctx_index]->rqs),
			GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, ctx->tags[hctx_index]->rqs);
		for (index = 0; index < nr_tags; index++) {
			struct request *rq = &requests[index];

			blk_rq_init(&ctx->q, rq);
			ctx->tags[hctx_index]->static_rqs[index] = rq;
		}
		hctx->tags = ctx->tags[hctx_index];
		hctx->sched_tags = ctx->tags[hctx_index];
		ctx->queue_hw_ctx[hctx_index] = hctx;
	}
	ctx->set.shared_tags = ctx->tags[0];
}

static void blk_mq_scheduler_test_set_mapping(struct blk_mq_scheduler_test *ctx,
					      struct blk_mq_hw_ctx *hctx)
{
	struct request_queue *q = &ctx->q;
	unsigned int cpu;
	unsigned int type;

	for_each_possible_cpu(cpu) {
		struct blk_mq_ctx *queue_ctx = per_cpu_ptr(q->queue_ctx, cpu);

		for (type = 0; type < HCTX_MAX_TYPES; type++)
			queue_ctx->hctxs[type] = hctx;
	}
}

static void
blk_mq_scheduler_test_attach_elevator(struct blk_mq_scheduler_test *ctx)
{
	hash_init(ctx->elevator.hash);
	mutex_init(&ctx->elevator.sysfs_lock);
	ctx->elevator.type = &ctx->type;
	ctx->type.ops.has_work = blk_mq_scheduler_test_has_work;
	ctx->type.ops.dispatch_request = blk_mq_scheduler_test_dispatch_request;
	ctx->type.ops.bio_merge = blk_mq_scheduler_test_bio_merge;
	ctx->type.ops.finish_request = blk_mq_scheduler_test_finish_request;
	ctx->q.elevator = &ctx->elevator;
}

static void blk_mq_scheduler_test_exit(struct kunit *test,
				       struct blk_mq_scheduler_test *ctx)
{
	struct request_queue *q = &ctx->q;
	unsigned long timeout = msecs_to_jiffies(SCHEDULER_TEST_TIMEOUT_MS);
	unsigned int index;
	long completed;

	timer_shutdown_sync(&q->timeout);
	for (index = 0; index < ctx->set.nr_hw_queues; index++)
		cancel_delayed_work_sync(&ctx->hctxs[index].run_work);
	KUNIT_ASSERT_EQ(test, q->mq_freeze_depth, 0);
	percpu_ref_kill(&q->q_usage_counter);
	completed = wait_for_completion_timeout(&ctx->released, timeout);
	KUNIT_ASSERT_TRUE(test, completed);
	KUNIT_ASSERT_TRUE(test, percpu_ref_is_zero(&q->q_usage_counter));
	rcu_barrier();
	percpu_ref_exit(&q->q_usage_counter);
	srcu_barrier(&ctx->set.tags_srcu);
	cleanup_srcu_struct(&ctx->set.tags_srcu);

	for (index = 0; index < ctx->set.nr_hw_queues; index++) {
		struct blk_mq_hw_ctx *hctx = &ctx->hctxs[index];

		sbitmap_free(&hctx->ctx_map);
		free_cpumask_var(hctx->cpumask);
		blk_mq_free_tags(&ctx->set, ctx->tags[index]);
	}
	free_percpu(q->queue_ctx);
}

static void blk_mq_scheduler_test_restart(struct kunit *test)
{
	struct blk_mq_scheduler_test *ctx;
	struct blk_mq_hw_ctx *hctx;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_test_init(test, ctx, 1, 4);
	hctx = &ctx->hctxs[0];

	KUNIT_EXPECT_FALSE(test,
			   test_bit(BLK_MQ_S_SCHED_RESTART, &hctx->state));
	blk_mq_sched_mark_restart_hctx(hctx);
	KUNIT_EXPECT_TRUE(test, test_bit(BLK_MQ_S_SCHED_RESTART, &hctx->state));
	blk_mq_sched_mark_restart_hctx(hctx);
	KUNIT_EXPECT_TRUE(test, test_bit(BLK_MQ_S_SCHED_RESTART, &hctx->state));

	__blk_mq_sched_restart(hctx);
	KUNIT_EXPECT_FALSE(test,
			   test_bit(BLK_MQ_S_SCHED_RESTART, &hctx->state));
	blk_mq_scheduler_test_exit(test, ctx);
}

static void blk_mq_scheduler_test_residual_dispatch(struct kunit *test)
{
	struct blk_mq_scheduler_test *ctx;
	struct blk_mq_hw_ctx *hctx;
	struct request *rq;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_test_init(test, ctx, 1, 4);
	blk_mq_scheduler_test_attach_elevator(ctx);
	ctx->has_work = false;
	hctx = &ctx->hctxs[0];

	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_WRITE, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	list_add_tail(&rq->queuelist, &hctx->dispatch);

	blk_mq_sched_dispatch_requests(hctx);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->issued));
	KUNIT_EXPECT_TRUE(test, list_empty(&hctx->dispatch));
	KUNIT_EXPECT_TRUE(test, test_bit(BLK_MQ_S_SCHED_RESTART, &hctx->state));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->has_work_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->dispatch_calls));

	blk_mq_end_request(rq, BLK_STS_OK);
	KUNIT_EXPECT_FALSE(test,
			   test_bit(BLK_MQ_S_SCHED_RESTART, &hctx->state));
	blk_mq_scheduler_test_exit(test, ctx);
}

static void blk_mq_scheduler_test_multi_hctx_dispatch(struct kunit *test)
{
	struct blk_mq_scheduler_test *ctx;
	struct request *first;
	struct request *second;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_test_init(test, ctx, 2, 4);
	blk_mq_scheduler_test_attach_elevator(ctx);
	ctx->has_work = true;
	ctx->budget_enabled = true;
	ctx->ops.get_budget = blk_mq_scheduler_test_get_budget;
	ctx->ops.put_budget = blk_mq_scheduler_test_put_budget;
	ctx->ops.set_rq_budget_token = blk_mq_scheduler_test_set_token;
	ctx->q.nr_requests = 2;

	blk_mq_scheduler_test_set_mapping(ctx, &ctx->hctxs[0]);
	first = blk_mq_alloc_request(&ctx->q, REQ_OP_WRITE, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(first));
	blk_mq_scheduler_test_set_mapping(ctx, &ctx->hctxs[1]);
	second = blk_mq_alloc_request(&ctx->q, REQ_OP_WRITE, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(second));

	ctx->dispatch_requests[0] = first;
	ctx->dispatch_requests[1] = second;
	ctx->nr_dispatch_requests = 2;
	blk_mq_sched_dispatch_requests(&ctx->hctxs[0]);

	KUNIT_EXPECT_PTR_EQ(test, &ctx->elevator, ctx->q.elevator);
	KUNIT_EXPECT_FALSE(test,
			   test_bit(BLK_MQ_S_STOPPED, &ctx->hctxs[0].state));
	KUNIT_EXPECT_FALSE(test, blk_queue_quiesced(&ctx->q));
	KUNIT_EXPECT_EQ(test, 3, atomic_read(&ctx->has_work_calls));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->issued));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->dispatch_calls));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->get_budget_calls));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->put_budget_calls));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->set_token_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->token_errors));
	KUNIT_EXPECT_TRUE(test, list_empty(&ctx->hctxs[0].dispatch));
	KUNIT_EXPECT_TRUE(test, list_empty(&ctx->hctxs[1].dispatch));

	blk_mq_end_request(first, BLK_STS_OK);
	blk_mq_end_request(second, BLK_STS_OK);
	blk_mq_scheduler_test_exit(test, ctx);
}

static void blk_mq_scheduler_test_software_dispatch(struct kunit *test)
{
	struct blk_mq_scheduler_test *ctx;
	struct blk_mq_hw_ctx *hctx;
	struct blk_mq_ctx *queue_ctx;
	struct request *rq;
	unsigned int bit;
	unsigned int next_bit;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_test_init(test, ctx, 1, 4);
	ctx->budget_enabled = true;
	ctx->ops.get_budget = blk_mq_scheduler_test_get_budget;
	ctx->ops.put_budget = blk_mq_scheduler_test_put_budget;
	ctx->ops.set_rq_budget_token = blk_mq_scheduler_test_set_token;
	hctx = &ctx->hctxs[0];

	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_WRITE, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	queue_ctx = rq->mq_ctx;
	bit = queue_ctx->index_hw[hctx->type];
	next_bit = bit + 1;
	if (next_bit == hctx->nr_ctx)
		next_bit = 0;
	list_add_tail(&rq->queuelist, &queue_ctx->rq_lists[hctx->type]);
	sbitmap_set_bit(&hctx->ctx_map, bit);
	KUNIT_EXPECT_PTR_EQ(test, queue_ctx, hctx->ctxs[bit]);

	hctx->dispatch_busy = 1;
	hctx->dispatch_from = queue_ctx;
	blk_mq_sched_dispatch_requests(hctx);

	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->issued));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->get_budget_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->put_budget_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->set_token_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->token_errors));
	KUNIT_EXPECT_TRUE(test, list_empty(&queue_ctx->rq_lists[hctx->type]));
	KUNIT_EXPECT_FALSE(test, sbitmap_any_bit_set(&hctx->ctx_map));
	KUNIT_EXPECT_PTR_EQ(test, hctx->ctxs[next_bit], hctx->dispatch_from);

	blk_mq_end_request(rq, BLK_STS_OK);
	blk_mq_scheduler_test_exit(test, ctx);
}

static void blk_mq_scheduler_test_bio_merge_case(struct kunit *test)
{
	struct blk_mq_scheduler_test *ctx;
	struct blk_mq_hw_ctx *hctx;
	struct blk_mq_ctx *queue_ctx;
	struct bio *bio;
	struct request *rq;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_test_init(test, ctx, 1, 4);
	blk_mq_scheduler_test_attach_elevator(ctx);
	ctx->bio_merge_result = true;
	bio = kunit_kzalloc(test, sizeof(*bio), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, bio);
	bio->bi_opf = REQ_OP_READ;

	KUNIT_EXPECT_TRUE(test, blk_mq_sched_bio_merge(&ctx->q, bio, 1));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->bio_merge_calls));

	ctx->q.elevator = NULL;
	bio->bi_opf = REQ_OP_READ | REQ_NOMERGE;
	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_READ, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	hctx = rq->mq_hctx;
	queue_ctx = rq->mq_ctx;
	list_add_tail(&rq->queuelist, &queue_ctx->rq_lists[hctx->type]);

	KUNIT_EXPECT_FALSE(test, blk_mq_sched_bio_merge(&ctx->q, bio, 1));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->bio_merge_calls));
	KUNIT_EXPECT_FALSE(test, list_empty(&queue_ctx->rq_lists[hctx->type]));

	list_del_init(&rq->queuelist);
	blk_mq_free_request(rq);
	blk_mq_scheduler_test_exit(test, ctx);
}

static void
blk_mq_scheduler_test_init_merge_pair(struct blk_mq_scheduler_test *ctx,
				      struct blk_mq_scheduler_merge_pair *pair,
				      blk_opf_t opf)
{
	struct queue_limits *limits = &ctx->q.limits;

	memset(pair, 0, sizeof(*pair));
	blk_rq_init(&ctx->q, &pair->first);
	blk_rq_init(&ctx->q, &pair->next);
	INIT_LIST_HEAD(&pair->free);

	pair->first.cmd_flags = opf;
	pair->next.cmd_flags = opf;
	pair->first.bio = &pair->first_bio;
	pair->first.biotail = &pair->first_bio;
	pair->next.bio = &pair->next_bio;
	pair->next.biotail = &pair->next_bio;
	pair->first_bio.bi_opf = opf;
	pair->next_bio.bi_opf = opf;
	pair->first_bio.bi_iter.bi_sector = 0;
	pair->next_bio.bi_iter.bi_sector = 8;
	pair->first_bio.bi_iter.bi_size = 4096;
	pair->next_bio.bi_iter.bi_size = 4096;
	pair->first.__data_len = 4096;
	pair->next.__data_len = 4096;
	pair->first.__sector = 0;
	pair->next.__sector = 8;
	pair->first.nr_phys_segments = 1;
	pair->next.nr_phys_segments = 1;

	limits->max_sectors = 1024;
	limits->max_hw_sectors = 1024;
	limits->max_write_zeroes_sectors = 1024;
	limits->max_discard_sectors = 1024;
	limits->max_secure_erase_sectors = 1024;
	limits->max_segments = 64;
	limits->max_discard_segments = 4;
}

static bool
blk_mq_scheduler_test_try_merge(struct blk_mq_scheduler_merge_pair *pair,
				struct request_queue *q)
{
	struct request *first = &pair->first;
	struct request *next = &pair->next;
	bool merged;

	q->last_merge = first;
	merged = blk_mq_sched_try_insert_merge(q, next, &pair->free);
	if (merged) {
		elv_rqhash_del(q, first);
		list_del_init(&next->queuelist);
	}
	q->last_merge = NULL;
	return merged;
}

static void blk_mq_scheduler_test_insert_merge(struct kunit *test)
{
	static const blk_opf_t rejected_ops[] = {
		REQ_OP_FLUSH,  REQ_OP_WRITE_ZEROES, REQ_OP_ZONE_APPEND,
		REQ_OP_DRV_IN, REQ_OP_DRV_OUT,
	};
	struct blk_mq_scheduler_test *ctx;
	struct blk_mq_scheduler_merge_pair *pair;
	unsigned int index;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_test_init(test, ctx, 1, 4);
	blk_mq_scheduler_test_attach_elevator(ctx);

	pair = kunit_kzalloc(test, sizeof(*pair), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, pair);
	blk_mq_scheduler_test_init_merge_pair(ctx, pair, REQ_OP_DISCARD);
	KUNIT_EXPECT_TRUE(test, blk_mq_scheduler_test_try_merge(pair, &ctx->q));

	for (index = 0; index < ARRAY_SIZE(rejected_ops); index++) {
		blk_mq_scheduler_test_init_merge_pair(ctx, pair,
						      rejected_ops[index]);
		KUNIT_EXPECT_FALSE(
			test, blk_mq_scheduler_test_try_merge(pair, &ctx->q));
	}

	blk_mq_scheduler_test_init_merge_pair(ctx, pair, REQ_OP_WRITE);
	pair->next.cmd_flags |= REQ_NOMERGE;
	KUNIT_EXPECT_FALSE(test,
			   blk_mq_scheduler_test_try_merge(pair, &ctx->q));

	blk_mq_scheduler_test_init_merge_pair(ctx, pair, REQ_OP_WRITE);
	pair->next.cmd_flags |= REQ_FUA;
	KUNIT_EXPECT_FALSE(test,
			   blk_mq_scheduler_test_try_merge(pair, &ctx->q));

	blk_mq_scheduler_test_init_merge_pair(ctx, pair, REQ_OP_WRITE);
	pair->next.cmd_flags |= REQ_PREFLUSH;
	KUNIT_EXPECT_FALSE(test,
			   blk_mq_scheduler_test_try_merge(pair, &ctx->q));

	blk_mq_scheduler_test_init_merge_pair(ctx, pair, REQ_OP_WRITE);
	pair->next.rq_flags |= RQF_STARTED;
	KUNIT_EXPECT_FALSE(test,
			   blk_mq_scheduler_test_try_merge(pair, &ctx->q));

	blk_mq_scheduler_test_init_merge_pair(ctx, pair, REQ_OP_WRITE);
	pair->next.rq_flags |= RQF_FLUSH_SEQ;
	KUNIT_EXPECT_FALSE(test,
			   blk_mq_scheduler_test_try_merge(pair, &ctx->q));

	blk_mq_scheduler_test_init_merge_pair(ctx, pair, REQ_OP_WRITE);
	pair->next.rq_flags |= RQF_SPECIAL_PAYLOAD;
	KUNIT_EXPECT_FALSE(test,
			   blk_mq_scheduler_test_try_merge(pair, &ctx->q));

	blk_mq_scheduler_test_exit(test, ctx);
}

static struct blk_mq_scheduler_resource_test *
blk_mq_scheduler_resource_from_queue(struct request_queue *q)
{
	return container_of(q->tag_set, struct blk_mq_scheduler_resource_test,
			    set);
}

static int blk_mq_scheduler_resource_init_request(struct blk_mq_tag_set *set,
						  struct request *rq,
						  unsigned int hctx_idx,
						  int node)
{
	struct blk_mq_scheduler_resource_test *ctx =
		container_of(set, struct blk_mq_scheduler_resource_test, set);

	atomic_inc(&ctx->init_request_calls);
	return 0;
}

static void blk_mq_scheduler_resource_exit_request(struct blk_mq_tag_set *set,
						   struct request *rq,
						   unsigned int hctx_idx)
{
	struct blk_mq_scheduler_resource_test *ctx =
		container_of(set, struct blk_mq_scheduler_resource_test, set);

	atomic_inc(&ctx->exit_request_calls);
}

static int blk_mq_scheduler_resource_init_sched(struct request_queue *q,
						struct elevator_queue *e)
{
	struct blk_mq_scheduler_resource_test *ctx =
		blk_mq_scheduler_resource_from_queue(q);

	atomic_inc(&ctx->init_sched_calls);
	if (ctx->fail_init_sched)
		return -EIO;
	q->elevator = e;
	return 0;
}

static int blk_mq_scheduler_resource_init_hctx(struct blk_mq_hw_ctx *hctx,
					       unsigned int hctx_idx)
{
	struct blk_mq_scheduler_resource_test *ctx =
		blk_mq_scheduler_resource_from_queue(hctx->queue);

	atomic_inc(&ctx->init_hctx_calls);
	if (hctx_idx == ctx->fail_init_hctx_index)
		return -EIO;
	hctx->sched_data = hctx;
	return 0;
}

static void blk_mq_scheduler_resource_exit_hctx(struct blk_mq_hw_ctx *hctx,
						unsigned int hctx_idx)
{
	struct blk_mq_scheduler_resource_test *ctx =
		blk_mq_scheduler_resource_from_queue(hctx->queue);

	atomic_inc(&ctx->exit_hctx_calls);
}

static void blk_mq_scheduler_resource_exit_sched(struct elevator_queue *e)
{
	struct blk_mq_scheduler_resource_test *ctx = container_of(
		e->type, struct blk_mq_scheduler_resource_test, type);

	atomic_inc(&ctx->exit_sched_calls);
}

static void *blk_mq_scheduler_resource_alloc_data(struct request_queue *q)
{
	struct blk_mq_scheduler_resource_test *ctx =
		blk_mq_scheduler_resource_from_queue(q);
	struct blk_mq_scheduler_resource_data *data;

	atomic_inc(&ctx->alloc_data_calls);
	switch (ctx->alloc_mode) {
	case SCHEDULER_TEST_DATA_NULL:
		return NULL;
	case SCHEDULER_TEST_DATA_ERROR:
		return ERR_PTR(-EIO);
	case SCHEDULER_TEST_DATA_NORMAL:
		data = kzalloc(sizeof(*data), GFP_KERNEL);
		if (!data)
			return NULL;
		data->test = ctx;
#ifdef CONFIG_RUST_BLOCK_MQ_SCHEDULER_STATE
		if (ctx->arm_res_batch_failure) {
			ctx->arm_res_batch_failure = false;
			rust_blk_mq_scheduler_state_test_fail_next(
				RUST_BLK_MQ_SCHEDULER_STATE_TEST_RES_BATCH);
		}
#endif
		return data;
	default:
		return NULL;
	}
}

static void blk_mq_scheduler_resource_free_data(void *data)
{
	struct blk_mq_scheduler_resource_data *resource_data = data;

	atomic_inc(&resource_data->test->free_data_calls);
	kfree(resource_data);
}

static void blk_mq_scheduler_resource_init(
	struct kunit *test, struct blk_mq_scheduler_resource_test *ctx,
	unsigned int nr_queues, unsigned int nr_hw_queues)
{
	unsigned int queue_index;
	unsigned int hctx_index;
	int ret;

	KUNIT_ASSERT_LE(test, nr_queues, ARRAY_SIZE(ctx->queues));
	KUNIT_ASSERT_LE(test, nr_hw_queues, ARRAY_SIZE(ctx->hctxs[0]));
	memset(ctx, 0, sizeof(*ctx));
	ctx->nr_queues = nr_queues;
	ctx->nr_hw_queues = nr_hw_queues;
	ctx->alloc_mode = SCHEDULER_TEST_DATA_NORMAL;
	ctx->fail_init_hctx_index = UINT_MAX;

	ctx->set.ops = &ctx->ops;
	ctx->set.nr_maps = 1;
	ctx->set.map[0].nr_queues = nr_hw_queues;
	ctx->set.nr_hw_queues = nr_hw_queues;
	ctx->set.queue_depth = 2;
	ctx->set.numa_node = NUMA_NO_NODE;
	ctx->set.map[0].mq_map = kunit_kcalloc(
		test, nr_cpu_ids, sizeof(*ctx->set.map[0].mq_map), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx->set.map[0].mq_map);
	for (hctx_index = 0; hctx_index < nr_cpu_ids; hctx_index++)
		ctx->set.map[0].mq_map[hctx_index] = hctx_index % nr_hw_queues;
	mutex_init(&ctx->set.tag_list_lock);
	INIT_LIST_HEAD(&ctx->set.tag_list);
	init_rwsem(&ctx->set.update_nr_hwq_lock);
	ret = init_srcu_struct(&ctx->set.tags_srcu);
	KUNIT_ASSERT_EQ(test, 0, ret);
	ctx->set.tags = kunit_kcalloc(test, nr_hw_queues,
				      sizeof(*ctx->set.tags), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx->set.tags);

	ctx->ops.init_request = blk_mq_scheduler_resource_init_request;
	ctx->ops.exit_request = blk_mq_scheduler_resource_exit_request;
	ctx->type.ops.init_sched = blk_mq_scheduler_resource_init_sched;
	ctx->type.ops.init_hctx = blk_mq_scheduler_resource_init_hctx;
	ctx->type.ops.exit_hctx = blk_mq_scheduler_resource_exit_hctx;
	ctx->type.ops.exit_sched = blk_mq_scheduler_resource_exit_sched;

	for (queue_index = 0; queue_index < nr_queues; queue_index++) {
		struct request_queue *q = &ctx->queues[queue_index];

		q->tag_set = &ctx->set;
		q->id = queue_index + 1;
		q->nr_hw_queues = nr_hw_queues;
		q->queue_hw_ctx = ctx->queue_hw_ctx[queue_index];
		q->node = NUMA_NO_NODE;
		mutex_init(&q->debugfs_mutex);
		list_add_tail(&q->tag_set_list, &ctx->set.tag_list);

		for (hctx_index = 0; hctx_index < nr_hw_queues; hctx_index++) {
			struct blk_mq_hw_ctx *hctx =
				&ctx->hctxs[queue_index][hctx_index];

			hctx->queue = q;
			hctx->flags = 0;
			ctx->queue_hw_ctx[queue_index][hctx_index] = hctx;
		}
	}
}

static void blk_mq_scheduler_resource_attach_elevator(
	struct blk_mq_scheduler_resource_test *ctx, unsigned int queue_index)
{
	struct request_queue *q = &ctx->queues[queue_index];
	struct elevator_queue *e = &ctx->synthetic[queue_index];

	hash_init(e->hash);
	mutex_init(&e->sysfs_lock);
	e->type = &ctx->type;
	q->elevator = e;
}

static void blk_mq_scheduler_resource_enable_sched_data(
	struct blk_mq_scheduler_resource_test *ctx)
{
	ctx->type.ops.alloc_sched_data = blk_mq_scheduler_resource_alloc_data;
	ctx->type.ops.free_sched_data = blk_mq_scheduler_resource_free_data;
}

static void
blk_mq_scheduler_resource_exit(struct blk_mq_scheduler_resource_test *ctx)
{
	srcu_barrier(&ctx->set.tags_srcu);
	cleanup_srcu_struct(&ctx->set.tags_srcu);
}

static noinline_for_stack void
blk_mq_scheduler_test_resource_allocation(struct kunit *test)
{
	struct blk_mq_scheduler_resource_test *ctx;
	struct blk_mq_tag_set *set;
	struct elevator_resources res;
	struct elevator_tags *et;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_resource_init(test, ctx, 2, 2);
	set = &ctx->set;

	et = blk_mq_alloc_sched_tags(set, 2, 2);
	KUNIT_ASSERT_NOT_NULL(test, et);
	KUNIT_EXPECT_EQ(test, 2U, et->nr_hw_queues);
	KUNIT_EXPECT_EQ(test, 2U, et->nr_requests);
	KUNIT_EXPECT_NOT_NULL(test, et->tags[0]);
	KUNIT_EXPECT_NOT_NULL(test, et->tags[1]);
	blk_mq_free_sched_tags(et, set);

	set->flags = BLK_MQ_F_TAG_HCTX_SHARED;
	et = blk_mq_alloc_sched_tags(set, 2, 2);
	KUNIT_ASSERT_NOT_NULL(test, et);
	KUNIT_EXPECT_EQ(test, 2U, et->nr_hw_queues);
	KUNIT_EXPECT_NOT_NULL(test, et->tags[0]);
	blk_mq_free_sched_tags(et, set);
	set->flags = 0;

	memset(&res, 0, sizeof(res));
	ret = blk_mq_alloc_sched_res(&ctx->queues[0], &ctx->type, &res, 2);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_NOT_NULL(test, res.et);
	KUNIT_EXPECT_PTR_EQ(test, NULL, res.data);
	blk_mq_free_sched_res(&res, &ctx->type, set);
	KUNIT_EXPECT_PTR_EQ(test, NULL, res.et);
	KUNIT_EXPECT_PTR_EQ(test, NULL, res.data);

	blk_mq_scheduler_resource_enable_sched_data(ctx);
	memset(&res, 0, sizeof(res));
	ret = blk_mq_alloc_sched_res(&ctx->queues[0], &ctx->type, &res, 2);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_NOT_NULL(test, res.et);
	KUNIT_EXPECT_NOT_NULL(test, res.data);
	blk_mq_free_sched_res(&res, &ctx->type, set);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->free_data_calls));
	KUNIT_EXPECT_PTR_EQ(test, NULL, res.data);

	ctx->alloc_mode = SCHEDULER_TEST_DATA_NULL;
	memset(&res, 0, sizeof(res));
	ret = blk_mq_alloc_sched_res(&ctx->queues[0], &ctx->type, &res, 2);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	memset(&res, 0, sizeof(res));

	ctx->alloc_mode = SCHEDULER_TEST_DATA_ERROR;
	memset(&res, 0, sizeof(res));
	ret = blk_mq_alloc_sched_res(&ctx->queues[0], &ctx->type, &res, 2);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	memset(&res, 0, sizeof(res));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->free_data_calls));
	blk_mq_scheduler_resource_exit(ctx);
}

static int blk_mq_scheduler_test_alloc_ctx_batch(struct xarray *xarray,
						 struct blk_mq_tag_set *set)
{
	int ret;

	down_write(&set->update_nr_hwq_lock);
	ret = blk_mq_alloc_sched_ctx_batch(xarray, set);
	up_write(&set->update_nr_hwq_lock);
	return ret;
}

static int blk_mq_scheduler_test_alloc_res_batch(struct xarray *xarray,
						 struct blk_mq_tag_set *set,
						 unsigned int nr_hw_queues)
{
	int ret;

	down_write(&set->update_nr_hwq_lock);
	ret = blk_mq_alloc_sched_res_batch(xarray, set, nr_hw_queues);
	up_write(&set->update_nr_hwq_lock);
	return ret;
}

static void blk_mq_scheduler_test_free_res_batch(struct xarray *xarray,
						 struct blk_mq_tag_set *set)
{
	down_write(&set->update_nr_hwq_lock);
	blk_mq_free_sched_res_batch(xarray, set);
	up_write(&set->update_nr_hwq_lock);
}

static noinline_for_stack void
blk_mq_scheduler_test_resource_batch(struct kunit *test)
{
	struct blk_mq_scheduler_resource_test *ctx;
	struct elv_change_ctx *change;
	struct xarray xarray;
	int ret;
	unsigned int index;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_resource_init(test, ctx, 2, 1);
	blk_mq_scheduler_resource_enable_sched_data(ctx);
	blk_mq_scheduler_resource_attach_elevator(ctx, 0);
	blk_mq_scheduler_resource_attach_elevator(ctx, 1);

	xa_init(&xarray);
	ret = blk_mq_scheduler_test_alloc_ctx_batch(&xarray, &ctx->set);
	KUNIT_ASSERT_EQ(test, 0, ret);
	for (index = 0; index < ctx->nr_queues; index++) {
		change = xa_load(&xarray, ctx->queues[index].id);
		KUNIT_ASSERT_NOT_NULL(test, change);
		change->type = &ctx->type;
	}

	ret = blk_mq_scheduler_test_alloc_res_batch(&xarray, &ctx->set, 1);
	KUNIT_ASSERT_EQ(test, 0, ret);
	for (index = 0; index < ctx->nr_queues; index++) {
		change = xa_load(&xarray, ctx->queues[index].id);
		KUNIT_ASSERT_NOT_NULL(test, change);
		KUNIT_EXPECT_NOT_NULL(test, change->res.et);
		KUNIT_EXPECT_NOT_NULL(test, change->res.data);
	}

	blk_mq_scheduler_test_free_res_batch(&xarray, &ctx->set);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->free_data_calls));
	for (index = 0; index < ctx->nr_queues; index++) {
		change = xa_load(&xarray, ctx->queues[index].id);
		KUNIT_ASSERT_NOT_NULL(test, change);
		KUNIT_EXPECT_PTR_EQ(test, NULL, change->res.et);
		KUNIT_EXPECT_PTR_EQ(test, NULL, change->res.data);
	}
	blk_mq_free_sched_ctx_batch(&xarray);
	KUNIT_EXPECT_TRUE(test, xa_empty(&xarray));
	xa_destroy(&xarray);
	blk_mq_scheduler_resource_exit(ctx);
}

static noinline_for_stack void
blk_mq_scheduler_test_init_exit(struct kunit *test)
{
	struct blk_mq_scheduler_resource_test *ctx;
	struct elevator_resources res;
	struct elevator_queue *elevator;
	struct blk_mq_tag_set *set;
	int ret;
	unsigned int index;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_resource_init(test, ctx, 1, 2);
	blk_mq_scheduler_resource_enable_sched_data(ctx);
	set = &ctx->set;

	memset(&res, 0, sizeof(res));
	ret = blk_mq_alloc_sched_res(&ctx->queues[0], &ctx->type, &res, 2);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_ASSERT_NOT_NULL(test, res.et);

	ret = blk_mq_init_sched(&ctx->queues[0], &ctx->type, &res);
	KUNIT_ASSERT_EQ(test, 0, ret);
	elevator = ctx->queues[0].elevator;
	KUNIT_ASSERT_NOT_NULL(test, elevator);
	KUNIT_EXPECT_PTR_EQ(test, &ctx->type, elevator->type);
	KUNIT_EXPECT_EQ(test, res.et->nr_requests, ctx->queues[0].nr_requests);
	for (index = 0; index < ctx->nr_hw_queues; index++) {
		KUNIT_EXPECT_PTR_EQ(test, res.et->tags[index],
				    ctx->hctxs[0][index].sched_tags);
		KUNIT_EXPECT_PTR_EQ(test, &ctx->hctxs[0][index],
				    ctx->hctxs[0][index].sched_data);
	}

	blk_mq_sched_reg_debugfs(&ctx->queues[0]);
	blk_mq_sched_unreg_debugfs(&ctx->queues[0]);
	mutex_lock(&ctx->queues[0].debugfs_mutex);
	mutex_unlock(&ctx->queues[0].debugfs_mutex);

	blk_mq_sched_free_rqs(&ctx->queues[0]);
	KUNIT_EXPECT_EQ(test, res.et->nr_requests * ctx->nr_hw_queues,
			atomic_read(&ctx->exit_request_calls));

	blk_mq_exit_sched(&ctx->queues[0], elevator);
	KUNIT_EXPECT_TRUE(test,
			  test_bit(ELEVATOR_FLAG_DYING, &elevator->flags));
	KUNIT_EXPECT_PTR_EQ(test, NULL, ctx->queues[0].elevator);
	KUNIT_EXPECT_EQ(test, ctx->nr_hw_queues,
			atomic_read(&ctx->exit_hctx_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->exit_sched_calls));
	for (index = 0; index < ctx->nr_hw_queues; index++) {
		KUNIT_EXPECT_PTR_EQ(test, NULL,
				    ctx->hctxs[0][index].sched_data);
		KUNIT_EXPECT_PTR_EQ(test, NULL,
				    ctx->hctxs[0][index].sched_tags);
	}

	kobject_put(&elevator->kobj);
	blk_mq_free_sched_res(&res, &ctx->type, set);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->free_data_calls));

	ctx->fail_init_sched = true;
	memset(&res, 0, sizeof(res));
	ret = blk_mq_alloc_sched_res(&ctx->queues[0], &ctx->type, &res, 2);
	KUNIT_ASSERT_EQ(test, 0, ret);
	ret = blk_mq_init_sched(&ctx->queues[0], &ctx->type, &res);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_PTR_EQ(test, NULL, ctx->queues[0].elevator);
	for (index = 0; index < ctx->nr_hw_queues; index++)
		KUNIT_EXPECT_PTR_EQ(test, NULL,
				    ctx->hctxs[0][index].sched_tags);
	blk_mq_free_sched_res(&res, &ctx->type, set);
	ctx->fail_init_sched = false;

	ctx->fail_init_hctx_index = 1;
	memset(&res, 0, sizeof(res));
	ret = blk_mq_alloc_sched_res(&ctx->queues[0], &ctx->type, &res, 2);
	KUNIT_ASSERT_EQ(test, 0, ret);
	ret = blk_mq_init_sched(&ctx->queues[0], &ctx->type, &res);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_PTR_EQ(test, NULL, ctx->queues[0].elevator);
	for (index = 0; index < ctx->nr_hw_queues; index++) {
		KUNIT_EXPECT_PTR_EQ(test, NULL,
				    ctx->hctxs[0][index].sched_data);
		KUNIT_EXPECT_PTR_EQ(test, NULL,
				    ctx->hctxs[0][index].sched_tags);
	}
	blk_mq_free_sched_res(&res, &ctx->type, set);
	blk_mq_scheduler_resource_exit(ctx);
}

static void blk_mq_scheduler_test_worker(struct work_struct *work)
{
	struct blk_mq_scheduler_worker *worker =
		container_of(work, struct blk_mq_scheduler_worker, work);
	struct blk_mq_scheduler_test *ctx = worker->fixture;
	struct blk_mq_hw_ctx *hctx = &ctx->hctxs[0];
	unsigned int iteration;

	worker->bio.bi_opf = REQ_OP_READ;

	for (iteration = 0; iteration < SCHEDULER_TEST_ITERATIONS;
	     iteration++) {
		struct elevator_tags *tags;
		struct list_head free;

		blk_mq_sched_mark_restart_hctx(hctx);
		__blk_mq_sched_restart(hctx);
		if (blk_mq_sched_bio_merge(&ctx->q, &worker->bio, 1))
			worker->error = -EIO;

		INIT_LIST_HEAD(&free);
		if (blk_mq_sched_try_insert_merge(
			    &ctx->q, &worker->merge_request, &free))
			worker->error = -EIO;
		blk_mq_sched_dispatch_requests(hctx);

		tags = blk_mq_alloc_sched_tags(&ctx->set, 1, 1);
		if (!tags) {
			worker->error = -ENOMEM;
			break;
		}
		blk_mq_free_sched_tags(tags, &ctx->set);
	}
	complete(&worker->done);
}

static void blk_mq_scheduler_test_concurrent(struct kunit *test)
{
	struct blk_mq_scheduler_worker *workers;
	struct blk_mq_scheduler_test *ctx;
	unsigned int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_test_init(test, ctx, 1, 4);
	blk_mq_scheduler_test_attach_elevator(ctx);
	ctx->has_work = false;
	ctx->bio_merge_result = false;
	workers = kunit_kcalloc(test, SCHEDULER_TEST_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	for (index = 0; index < SCHEDULER_TEST_WORKERS; index++) {
		workers[index].fixture = ctx;
		blk_rq_init(&ctx->q, &workers[index].merge_request);
		workers[index].merge_request.cmd_flags = REQ_OP_READ;
		workers[index].merge_request.__sector = 0;
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, blk_mq_scheduler_test_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}

	for (index = 0; index < SCHEDULER_TEST_WORKERS; index++) {
		unsigned long timeout =
			msecs_to_jiffies(SCHEDULER_TEST_TIMEOUT_MS);
		long completed;

		completed = wait_for_completion_timeout(&workers[index].done,
							timeout);
		KUNIT_ASSERT_TRUE(test, completed);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
	}
	KUNIT_EXPECT_EQ(test,
			SCHEDULER_TEST_WORKERS * SCHEDULER_TEST_ITERATIONS,
			atomic_read(&ctx->bio_merge_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->issued));
	blk_mq_scheduler_test_exit(test, ctx);
}

#ifdef CONFIG_RUST_BLOCK_MQ_SCHEDULER_STATE
static noinline_for_stack void
blk_mq_scheduler_test_fail_contexts(struct kunit *test)
{
	struct blk_mq_scheduler_resource_test *ctx;
	struct xarray xarray;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_resource_init(test, ctx, 1, 1);
	xa_init(&xarray);

	rust_blk_mq_scheduler_state_test_fail_next(
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_ALLOC_CTX);
	ret = blk_mq_scheduler_test_alloc_ctx_batch(&xarray, &ctx->set);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_TRUE(test, xa_empty(&xarray));
	KUNIT_EXPECT_EQ(test, 1,
			rust_blk_mq_scheduler_state_test_failure_count());

	ret = blk_mq_scheduler_test_alloc_ctx_batch(&xarray, &ctx->set);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_FALSE(test, xa_empty(&xarray));
	blk_mq_free_sched_ctx_batch(&xarray);

	rust_blk_mq_scheduler_state_test_fail_next(
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_INSERT_CTX);
	ret = blk_mq_scheduler_test_alloc_ctx_batch(&xarray, &ctx->set);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_TRUE(test, xa_empty(&xarray));
	KUNIT_EXPECT_EQ(test, 2,
			rust_blk_mq_scheduler_state_test_failure_count());

	ret = blk_mq_scheduler_test_alloc_ctx_batch(&xarray, &ctx->set);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_FALSE(test, xa_empty(&xarray));
	blk_mq_free_sched_ctx_batch(&xarray);
	xa_destroy(&xarray);
	blk_mq_scheduler_resource_exit(ctx);
}

static noinline_for_stack void
blk_mq_scheduler_test_fail_tags_and_data(struct kunit *test)
{
	struct blk_mq_scheduler_resource_test *ctx;
	struct elevator_resources res;
	struct elevator_tags *tags;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_resource_init(test, ctx, 1, 1);
	blk_mq_scheduler_resource_enable_sched_data(ctx);

	rust_blk_mq_scheduler_state_test_fail_next(
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_ALLOC_TAGS);
	tags = blk_mq_alloc_sched_tags(&ctx->set, 1, 2);
	KUNIT_EXPECT_PTR_EQ(test, NULL, tags);
	KUNIT_EXPECT_EQ(test, 3,
			rust_blk_mq_scheduler_state_test_failure_count());
	tags = blk_mq_alloc_sched_tags(&ctx->set, 1, 2);
	KUNIT_ASSERT_NOT_NULL(test, tags);
	blk_mq_free_sched_tags(tags, &ctx->set);

	memset(&res, 0, sizeof(res));
	rust_blk_mq_scheduler_state_test_fail_next(
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_RES_DATA);
	ret = blk_mq_alloc_sched_res(&ctx->queues[0], &ctx->type, &res, 1);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_PTR_EQ(test, NULL, res.et);
	KUNIT_EXPECT_PTR_EQ(test, NULL, res.data);
	KUNIT_EXPECT_EQ(test, 4,
			rust_blk_mq_scheduler_state_test_failure_count());

	ret = blk_mq_alloc_sched_res(&ctx->queues[0], &ctx->type, &res, 1);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_NOT_NULL(test, res.et);
	KUNIT_EXPECT_NOT_NULL(test, res.data);
	blk_mq_free_sched_res(&res, &ctx->type, &ctx->set);
	blk_mq_scheduler_resource_exit(ctx);
}

static noinline_for_stack void
blk_mq_scheduler_test_fail_resource_batch(struct kunit *test)
{
	struct blk_mq_scheduler_resource_test *ctx;
	struct xarray xarray;
	int ret;
	unsigned int index;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_resource_init(test, ctx, 2, 1);
	blk_mq_scheduler_resource_enable_sched_data(ctx);
	blk_mq_scheduler_resource_attach_elevator(ctx, 0);
	blk_mq_scheduler_resource_attach_elevator(ctx, 1);
	xa_init(&xarray);

	ret = blk_mq_scheduler_test_alloc_ctx_batch(&xarray, &ctx->set);
	KUNIT_ASSERT_EQ(test, 0, ret);
	for (index = 0; index < ctx->nr_queues; index++) {
		struct elv_change_ctx *change =
			xa_load(&xarray, ctx->queues[index].id);

		KUNIT_ASSERT_NOT_NULL(test, change);
		change->type = &ctx->type;
	}

	ctx->arm_res_batch_failure = true;
	ret = blk_mq_scheduler_test_alloc_res_batch(&xarray, &ctx->set, 1);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->free_data_calls));
	KUNIT_EXPECT_EQ(test, 5,
			rust_blk_mq_scheduler_state_test_failure_count());

	ret = blk_mq_scheduler_test_alloc_res_batch(&xarray, &ctx->set, 1);
	KUNIT_EXPECT_EQ(test, 0, ret);
	blk_mq_scheduler_test_free_res_batch(&xarray, &ctx->set);
	KUNIT_EXPECT_EQ(test, 3, atomic_read(&ctx->free_data_calls));
	blk_mq_free_sched_ctx_batch(&xarray);
	xa_destroy(&xarray);
	blk_mq_scheduler_resource_exit(ctx);
}

static noinline_for_stack void
blk_mq_scheduler_test_fail_init_sched(struct kunit *test)
{
	struct blk_mq_scheduler_resource_test *ctx;
	struct elevator_resources res;
	struct elevator_queue *elevator;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_resource_init(test, ctx, 1, 1);
	blk_mq_scheduler_resource_enable_sched_data(ctx);
	memset(&res, 0, sizeof(res));
	ret = blk_mq_alloc_sched_res(&ctx->queues[0], &ctx->type, &res, 1);
	KUNIT_ASSERT_EQ(test, 0, ret);

	rust_blk_mq_scheduler_state_test_fail_next(
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_INIT_SCHED);
	ret = blk_mq_init_sched(&ctx->queues[0], &ctx->type, &res);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_PTR_EQ(test, NULL, ctx->queues[0].elevator);
	KUNIT_EXPECT_PTR_EQ(test, NULL, ctx->hctxs[0][0].sched_tags);
	KUNIT_EXPECT_EQ(test, 6,
			rust_blk_mq_scheduler_state_test_failure_count());

	ret = blk_mq_init_sched(&ctx->queues[0], &ctx->type, &res);
	KUNIT_EXPECT_EQ(test, 0, ret);
	elevator = ctx->queues[0].elevator;
	KUNIT_ASSERT_NOT_NULL(test, elevator);
	blk_mq_exit_sched(&ctx->queues[0], elevator);
	kobject_put(&elevator->kobj);
	blk_mq_free_sched_res(&res, &ctx->type, &ctx->set);
	blk_mq_scheduler_resource_exit(ctx);
}

static noinline_for_stack void
blk_mq_scheduler_test_fail_init_hctx(struct kunit *test)
{
	struct blk_mq_scheduler_resource_test *ctx;
	struct elevator_resources res;
	struct elevator_queue *elevator;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_resource_init(test, ctx, 1, 2);
	blk_mq_scheduler_resource_enable_sched_data(ctx);
	memset(&res, 0, sizeof(res));
	ret = blk_mq_alloc_sched_res(&ctx->queues[0], &ctx->type, &res, 2);
	KUNIT_ASSERT_EQ(test, 0, ret);

	rust_blk_mq_scheduler_state_test_fail_next(
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_INIT_HCTX);
	ret = blk_mq_init_sched(&ctx->queues[0], &ctx->type, &res);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_PTR_EQ(test, NULL, ctx->queues[0].elevator);
	KUNIT_EXPECT_PTR_EQ(test, NULL, ctx->hctxs[0][0].sched_data);
	KUNIT_EXPECT_PTR_EQ(test, NULL, ctx->hctxs[0][0].sched_tags);
	KUNIT_EXPECT_PTR_EQ(test, NULL, ctx->hctxs[0][1].sched_data);
	KUNIT_EXPECT_PTR_EQ(test, NULL, ctx->hctxs[0][1].sched_tags);
	KUNIT_EXPECT_EQ(test, 7,
			rust_blk_mq_scheduler_state_test_failure_count());

	ret = blk_mq_init_sched(&ctx->queues[0], &ctx->type, &res);
	KUNIT_EXPECT_EQ(test, 0, ret);
	elevator = ctx->queues[0].elevator;
	KUNIT_ASSERT_NOT_NULL(test, elevator);
	blk_mq_exit_sched(&ctx->queues[0], elevator);
	kobject_put(&elevator->kobj);
	blk_mq_free_sched_res(&res, &ctx->type, &ctx->set);
	blk_mq_scheduler_resource_exit(ctx);
}

static noinline_for_stack void
blk_mq_scheduler_test_fail_budget(struct kunit *test)
{
	struct blk_mq_scheduler_test *ctx;
	struct request *rq;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_test_init(test, ctx, 1, 4);
	blk_mq_scheduler_test_attach_elevator(ctx);
	ctx->has_work = true;
	ctx->budget_enabled = true;
	ctx->ops.get_budget = blk_mq_scheduler_test_get_budget;
	ctx->ops.put_budget = blk_mq_scheduler_test_put_budget;
	ctx->ops.set_rq_budget_token = blk_mq_scheduler_test_set_token;
	ctx->q.nr_requests = 1;

	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_WRITE, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	ctx->dispatch_requests[0] = rq;
	ctx->nr_dispatch_requests = 1;
	ctx->q.nr_hw_queues = 0;

	rust_blk_mq_scheduler_state_test_fail_next(
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_BUDGET);
	blk_mq_sched_dispatch_requests(&ctx->hctxs[0]);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->issued));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->dispatch_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->get_budget_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->put_budget_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->set_token_calls));
	KUNIT_EXPECT_EQ(test, MQ_RQ_IDLE, rq->state);
	KUNIT_EXPECT_EQ(test, 8,
			rust_blk_mq_scheduler_state_test_failure_count());

	blk_mq_sched_dispatch_requests(&ctx->hctxs[0]);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->issued));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->dispatch_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->set_token_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->token_errors));
	blk_mq_end_request(rq, BLK_STS_OK);
	blk_mq_scheduler_test_exit(test, ctx);
}

static noinline_for_stack void
blk_mq_scheduler_test_fail_dispatch(struct kunit *test)
{
	struct blk_mq_scheduler_test *ctx;
	struct request *rq;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_test_init(test, ctx, 1, 4);
	blk_mq_scheduler_test_attach_elevator(ctx);
	ctx->has_work = true;
	ctx->budget_enabled = true;
	ctx->ops.get_budget = blk_mq_scheduler_test_get_budget;
	ctx->ops.put_budget = blk_mq_scheduler_test_put_budget;
	ctx->ops.set_rq_budget_token = blk_mq_scheduler_test_set_token;
	ctx->q.nr_requests = 1;

	rq = blk_mq_alloc_request(&ctx->q, REQ_OP_WRITE, BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	ctx->dispatch_requests[0] = rq;
	ctx->nr_dispatch_requests = 1;
	ctx->q.nr_hw_queues = 0;

	rust_blk_mq_scheduler_state_test_fail_next(
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_DISPATCH);
	blk_mq_sched_dispatch_requests(&ctx->hctxs[0]);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->issued));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->dispatch_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->get_budget_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->put_budget_calls));
	KUNIT_EXPECT_EQ(test, MQ_RQ_IDLE, rq->state);
	KUNIT_EXPECT_EQ(test, 9,
			rust_blk_mq_scheduler_state_test_failure_count());

	blk_mq_sched_dispatch_requests(&ctx->hctxs[0]);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->issued));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->dispatch_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->set_token_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->token_errors));
	blk_mq_end_request(rq, BLK_STS_OK);
	blk_mq_scheduler_test_exit(test, ctx);
}

static noinline_for_stack void
blk_mq_scheduler_test_fail_merge(struct kunit *test)
{
	struct blk_mq_scheduler_merge_pair *pair;
	struct blk_mq_scheduler_test *ctx;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	blk_mq_scheduler_test_init(test, ctx, 1, 4);
	blk_mq_scheduler_test_attach_elevator(ctx);
	pair = kunit_kzalloc(test, sizeof(*pair), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, pair);
	blk_mq_scheduler_test_init_merge_pair(ctx, pair, REQ_OP_DISCARD);

	rust_blk_mq_scheduler_state_test_fail_next(
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_MERGE);
	KUNIT_EXPECT_FALSE(test,
			   blk_mq_scheduler_test_try_merge(pair, &ctx->q));
	KUNIT_EXPECT_EQ(test, 10,
			rust_blk_mq_scheduler_state_test_failure_count());

	KUNIT_EXPECT_TRUE(test, blk_mq_scheduler_test_try_merge(pair, &ctx->q));
	blk_mq_scheduler_test_exit(test, ctx);
}

static void blk_mq_scheduler_test_failure_recovery(struct kunit *test)
{
	rust_blk_mq_scheduler_state_test_reset();
	blk_mq_scheduler_test_fail_contexts(test);
	blk_mq_scheduler_test_fail_tags_and_data(test);
	blk_mq_scheduler_test_fail_resource_batch(test);
	blk_mq_scheduler_test_fail_init_sched(test);
	blk_mq_scheduler_test_fail_init_hctx(test);
	blk_mq_scheduler_test_fail_budget(test);
	blk_mq_scheduler_test_fail_dispatch(test);
	blk_mq_scheduler_test_fail_merge(test);
	KUNIT_EXPECT_EQ(test, 10,
			rust_blk_mq_scheduler_state_test_failure_count());
	rust_blk_mq_scheduler_state_test_reset();
}

static noinline_for_stack void blk_mq_scheduler_test_trace(struct kunit *test)
{
	static const unsigned int expected[] = {
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_ALLOC_CTX,
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_INSERT_CTX,
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_ALLOC_TAGS,
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_RES_DATA,
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_ALLOC_TAGS,
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_RES_DATA,
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_INIT_SCHED,
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_INIT_HCTX,
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_ALLOC_CTX,
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_INSERT_CTX,
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_RES_BATCH,
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_ALLOC_TAGS,
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_RES_DATA,
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_BUDGET,
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_DISPATCH,
		RUST_BLK_MQ_SCHEDULER_STATE_TEST_MERGE,
	};
	struct blk_mq_scheduler_test *dispatch_ctx;
	struct blk_mq_scheduler_resource_test *resource_ctx;
	struct blk_mq_scheduler_merge_pair *pair;
	struct elevator_resources res;
	struct elevator_queue *elevator;
	struct request *rq;
	struct xarray xarray;
	unsigned int index;
	int ret;

	rust_blk_mq_scheduler_state_test_reset();
	rust_blk_mq_scheduler_state_test_capture(true);

	resource_ctx = kunit_kzalloc(test, sizeof(*resource_ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, resource_ctx);
	blk_mq_scheduler_resource_init(test, resource_ctx, 1, 1);
	blk_mq_scheduler_resource_enable_sched_data(resource_ctx);

	xa_init(&xarray);
	ret = blk_mq_scheduler_test_alloc_ctx_batch(&xarray,
						    &resource_ctx->set);
	KUNIT_ASSERT_EQ(test, 0, ret);
	blk_mq_free_sched_ctx_batch(&xarray);
	xa_destroy(&xarray);

	memset(&res, 0, sizeof(res));
	ret = blk_mq_alloc_sched_res(&resource_ctx->queues[0],
				     &resource_ctx->type, &res, 1);
	KUNIT_ASSERT_EQ(test, 0, ret);
	blk_mq_free_sched_res(&res, &resource_ctx->type, &resource_ctx->set);

	memset(&res, 0, sizeof(res));
	ret = blk_mq_alloc_sched_res(&resource_ctx->queues[0],
				     &resource_ctx->type, &res, 1);
	KUNIT_ASSERT_EQ(test, 0, ret);
	ret = blk_mq_init_sched(&resource_ctx->queues[0], &resource_ctx->type,
				&res);
	KUNIT_ASSERT_EQ(test, 0, ret);
	elevator = resource_ctx->queues[0].elevator;
	KUNIT_ASSERT_NOT_NULL(test, elevator);

	xa_init(&xarray);
	ret = blk_mq_scheduler_test_alloc_ctx_batch(&xarray,
						    &resource_ctx->set);
	KUNIT_ASSERT_EQ(test, 0, ret);
	ret = blk_mq_scheduler_test_alloc_res_batch(&xarray, &resource_ctx->set,
						    1);
	KUNIT_ASSERT_EQ(test, 0, ret);
	blk_mq_scheduler_test_free_res_batch(&xarray, &resource_ctx->set);
	blk_mq_free_sched_ctx_batch(&xarray);
	xa_destroy(&xarray);

	blk_mq_exit_sched(&resource_ctx->queues[0], elevator);
	kobject_put(&elevator->kobj);
	blk_mq_free_sched_res(&res, &resource_ctx->type, &resource_ctx->set);
	blk_mq_scheduler_resource_exit(resource_ctx);

	dispatch_ctx = kunit_kzalloc(test, sizeof(*dispatch_ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, dispatch_ctx);
	blk_mq_scheduler_test_init(test, dispatch_ctx, 1, 4);
	blk_mq_scheduler_test_attach_elevator(dispatch_ctx);
	dispatch_ctx->has_work = true;
	dispatch_ctx->budget_enabled = true;
	dispatch_ctx->ops.get_budget = blk_mq_scheduler_test_get_budget;
	dispatch_ctx->ops.put_budget = blk_mq_scheduler_test_put_budget;
	dispatch_ctx->ops.set_rq_budget_token = blk_mq_scheduler_test_set_token;
	dispatch_ctx->q.nr_requests = 1;

	rq = blk_mq_alloc_request(&dispatch_ctx->q, REQ_OP_WRITE,
				  BLK_MQ_REQ_NOWAIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rq));
	dispatch_ctx->dispatch_requests[0] = rq;
	dispatch_ctx->nr_dispatch_requests = 1;
	dispatch_ctx->q.nr_hw_queues = 0;
	blk_mq_sched_dispatch_requests(&dispatch_ctx->hctxs[0]);
	blk_mq_end_request(rq, BLK_STS_OK);

	pair = kunit_kzalloc(test, sizeof(*pair), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, pair);
	blk_mq_scheduler_test_init_merge_pair(dispatch_ctx, pair,
					      REQ_OP_DISCARD);
	KUNIT_EXPECT_TRUE(
		test, blk_mq_scheduler_test_try_merge(pair, &dispatch_ctx->q));

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(expected),
			rust_blk_mq_scheduler_state_test_trace_count());
	for (index = 0; index < ARRAY_SIZE(expected); index++)
		KUNIT_EXPECT_EQ(
			test, expected[index],
			rust_blk_mq_scheduler_state_test_trace_at(index));
	KUNIT_EXPECT_EQ(test, 2,
			rust_blk_mq_scheduler_state_test_count(
				RUST_BLK_MQ_SCHEDULER_STATE_TEST_ALLOC_CTX));
	KUNIT_EXPECT_EQ(test, 2,
			rust_blk_mq_scheduler_state_test_count(
				RUST_BLK_MQ_SCHEDULER_STATE_TEST_INSERT_CTX));
	KUNIT_EXPECT_EQ(test, 3,
			rust_blk_mq_scheduler_state_test_count(
				RUST_BLK_MQ_SCHEDULER_STATE_TEST_ALLOC_TAGS));
	KUNIT_EXPECT_EQ(test, 3,
			rust_blk_mq_scheduler_state_test_count(
				RUST_BLK_MQ_SCHEDULER_STATE_TEST_RES_DATA));
	KUNIT_EXPECT_EQ(test, 1,
			rust_blk_mq_scheduler_state_test_count(
				RUST_BLK_MQ_SCHEDULER_STATE_TEST_RES_BATCH));
	KUNIT_EXPECT_EQ(test, 1,
			rust_blk_mq_scheduler_state_test_count(
				RUST_BLK_MQ_SCHEDULER_STATE_TEST_INIT_SCHED));
	KUNIT_EXPECT_EQ(test, 1,
			rust_blk_mq_scheduler_state_test_count(
				RUST_BLK_MQ_SCHEDULER_STATE_TEST_INIT_HCTX));
	KUNIT_EXPECT_EQ(test, 1,
			rust_blk_mq_scheduler_state_test_count(
				RUST_BLK_MQ_SCHEDULER_STATE_TEST_BUDGET));
	KUNIT_EXPECT_EQ(test, 1,
			rust_blk_mq_scheduler_state_test_count(
				RUST_BLK_MQ_SCHEDULER_STATE_TEST_DISPATCH));
	KUNIT_EXPECT_EQ(test, 1,
			rust_blk_mq_scheduler_state_test_count(
				RUST_BLK_MQ_SCHEDULER_STATE_TEST_MERGE));

	rust_blk_mq_scheduler_state_test_reset();
	blk_mq_scheduler_test_exit(test, dispatch_ctx);
}
#endif

static struct kunit_case blk_mq_scheduler_state_test_cases[] = {
	KUNIT_CASE(blk_mq_scheduler_test_restart),
	KUNIT_CASE(blk_mq_scheduler_test_residual_dispatch),
	KUNIT_CASE(blk_mq_scheduler_test_multi_hctx_dispatch),
	KUNIT_CASE(blk_mq_scheduler_test_software_dispatch),
	KUNIT_CASE(blk_mq_scheduler_test_bio_merge_case),
	KUNIT_CASE(blk_mq_scheduler_test_insert_merge),
	KUNIT_CASE(blk_mq_scheduler_test_resource_allocation),
	KUNIT_CASE(blk_mq_scheduler_test_resource_batch),
	KUNIT_CASE(blk_mq_scheduler_test_init_exit),
	KUNIT_CASE(blk_mq_scheduler_test_concurrent),
#ifdef CONFIG_RUST_BLOCK_MQ_SCHEDULER_STATE
	KUNIT_CASE(blk_mq_scheduler_test_failure_recovery),
	KUNIT_CASE(blk_mq_scheduler_test_trace),
#endif
	{}
};

static struct kunit_suite blk_mq_scheduler_state_test_suite = {
	.name = "blk_mq_scheduler_state",
	.test_cases = blk_mq_scheduler_state_test_cases,
};

kunit_test_suite(blk_mq_scheduler_state_test_suite);
