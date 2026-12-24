// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/blk-mq.h>
#include <linux/blkdev.h>
#include <linux/completion.h>
#include <linux/lockdep.h>
#include <linux/percpu-refcount.h>
#include <linux/rbtree.h>
#include <linux/rcupdate.h>
#include <linux/timer.h>
#include <linux/workqueue.h>
#include <linux/block-throttle-state-rust.h>

#include "../../block/blk-cgroup.h"
#include "../../block/blk-throttle.h"

#define BLOCK_THROTTLE_TEST_WORKERS 4
#define BLOCK_THROTTLE_TEST_TIMEOUT_MS 30000
#define BLOCK_THROTTLE_TEST_BIO_SIZE 4096

struct block_throttle_test {
	struct gendisk disk;
	struct request_queue queue;
	struct block_device bdev;
	struct blkcg_gq blkg;
	struct blkcg_gq parent;
	struct throtl_grp tg;
	struct throtl_data td;
	struct bio bio[2];
	struct completion queue_released;
	struct completion blkg_released;
	atomic_t submits;
};

struct block_throttle_test_worker {
	struct work_struct work;
	struct block_throttle_test *fixture;
	struct bio bio;
	struct completion bio_done;
	struct completion work_done;
	bool throttled;
};

static void block_throttle_test_endio(struct bio *bio)
{
	complete(bio->bi_private);
}

static void block_throttle_test_submit_bio(struct bio *bio)
{
	struct block_throttle_test *ctx;

	ctx = container_of(bio->bi_bdev->bd_disk, struct block_throttle_test,
			   disk);
	atomic_inc(&ctx->submits);
	bio_endio(bio);
}

static const struct block_device_operations block_throttle_test_fops = {
	.submit_bio = block_throttle_test_submit_bio,
};

static void block_throttle_test_noop_timer(struct timer_list *timer)
{
}

#ifndef CONFIG_RUST_BLOCK_THROTTLE_STATE
static void block_throttle_test_noop_work(struct work_struct *work)
{
}
#endif

static void block_throttle_test_queue_release(struct percpu_ref *ref)
{
	struct block_throttle_test *ctx;

	ctx = container_of(ref, struct block_throttle_test,
			   queue.q_usage_counter);
	complete(&ctx->queue_released);
}

static void block_throttle_test_blkg_release(struct percpu_ref *ref)
{
	struct block_throttle_test *ctx;

	ctx = container_of(ref, struct block_throttle_test, blkg.refcnt);
	complete(&ctx->blkg_released);
}

static void block_throttle_test_qnode_init(struct throtl_qnode *qn,
					   struct throtl_grp *tg)
{
	INIT_LIST_HEAD(&qn->node);
	bio_list_init(&qn->bios_bps);
	bio_list_init(&qn->bios_iops);
	qn->tg = tg;
}

static void
block_throttle_test_service_queue_init(struct throtl_service_queue *sq)
{
	INIT_LIST_HEAD(&sq->queued[READ]);
	INIT_LIST_HEAD(&sq->queued[WRITE]);
	sq->pending_tree = RB_ROOT_CACHED;
	timer_setup(&sq->pending_timer, block_throttle_test_noop_timer, 0);
}

static void block_throttle_test_init(struct kunit *test,
				     struct block_throttle_test *ctx)
{
	struct request_queue *q = &ctx->queue;
	int ret;

#ifdef CONFIG_LOCKDEP
	static struct lock_class_key io_key;
	static struct lock_class_key queue_key;
#endif

	memset(ctx, 0, sizeof(*ctx));
	spin_lock_init(&q->queue_lock);
	init_waitqueue_head(&q->mq_freeze_wq);
	mutex_init(&q->mq_freeze_lock);
	blkg_init_queue(q);
	q->node = 0;
	q->disk = &ctx->disk;
	q->root_blkg = &ctx->blkg;
	q->td = &ctx->td;

#ifdef CONFIG_LOCKDEP
	lockdep_init_map(&q->io_lockdep_map, "block_throttle_test_io", &io_key,
			 0);
	lockdep_init_map(&q->q_lockdep_map, "block_throttle_test_queue",
			 &queue_key, 0);
#endif

	ctx->disk.queue = q;
	ctx->disk.fops = &block_throttle_test_fops;
	ctx->bdev.bd_disk = &ctx->disk;
	ctx->bdev.bd_queue = q;
	bdev_set_flag(&ctx->bdev, BD_HAS_SUBMIT_BIO);

	block_throttle_test_service_queue_init(&ctx->td.service_queue);
	ctx->td.queue = q;
#ifdef CONFIG_RUST_BLOCK_THROTTLE_STATE
	INIT_WORK(&ctx->td.dispatch_work, blk_throtl_dispatch_work_fn);
#else
	INIT_WORK(&ctx->td.dispatch_work, block_throttle_test_noop_work);
#endif

	ctx->blkg.q = q;
	ctx->blkg.blkcg = &blkcg_root;
	ctx->blkg.parent = &ctx->parent;
	ctx->blkg.online = true;
	ctx->parent.q = q;
	ctx->parent.blkcg = &blkcg_root;

	ctx->tg.pd.blkg = &ctx->blkg;
	ctx->tg.pd.plid = blkcg_policy_throtl.plid;
	ctx->tg.pd.online = true;
	KUNIT_ASSERT_TRUE(test, ctx->tg.pd.plid >= 0);
	KUNIT_ASSERT_LT(test, ctx->tg.pd.plid, BLKCG_MAX_POLS);
	ctx->blkg.pd[ctx->tg.pd.plid] = &ctx->tg.pd;
	__set_bit(ctx->tg.pd.plid, q->blkcg_pols);
	ctx->tg.td = &ctx->td;
	block_throttle_test_service_queue_init(&ctx->tg.service_queue);
	ctx->tg.service_queue.parent_sq = &ctx->td.service_queue;
	for (int rw = 0; rw <= WRITE; rw++) {
		block_throttle_test_qnode_init(&ctx->tg.qnode_on_self[rw],
					       &ctx->tg);
		block_throttle_test_qnode_init(&ctx->tg.qnode_on_parent[rw],
					       &ctx->tg);
		ctx->tg.bps[rw] = U64_MAX;
		ctx->tg.iops[rw] = UINT_MAX;
	}
	RB_CLEAR_NODE(&ctx->tg.rb_node);

	init_completion(&ctx->queue_released);
	ret = percpu_ref_init(&q->q_usage_counter,
			      block_throttle_test_queue_release,
			      PERCPU_REF_INIT_ATOMIC, GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, 0, ret);

	init_completion(&ctx->blkg_released);
	ret = percpu_ref_init(&ctx->blkg.refcnt,
			      block_throttle_test_blkg_release,
			      PERCPU_REF_INIT_ATOMIC, GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, 0, ret);
}

static void block_throttle_test_exit(struct kunit *test,
				     struct block_throttle_test *ctx)
{
	unsigned long timeout =
		msecs_to_jiffies(BLOCK_THROTTLE_TEST_TIMEOUT_MS);

	timer_shutdown_sync(&ctx->td.service_queue.pending_timer);
	timer_shutdown_sync(&ctx->tg.service_queue.pending_timer);
	cancel_work_sync(&ctx->td.dispatch_work);
	for (int index = 0; index < ARRAY_SIZE(ctx->bio); index++)
		bio_uninit(&ctx->bio[index]);

	percpu_ref_kill(&ctx->blkg.refcnt);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(&ctx->blkg_released,
							    timeout));
	KUNIT_ASSERT_TRUE(test, percpu_ref_is_zero(&ctx->blkg.refcnt));

	percpu_ref_kill(&ctx->queue.q_usage_counter);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&ctx->queue_released, timeout));
	KUNIT_ASSERT_TRUE(test,
			  percpu_ref_is_zero(&ctx->queue.q_usage_counter));

	rcu_barrier();
	percpu_ref_exit(&ctx->blkg.refcnt);
	percpu_ref_exit(&ctx->queue.q_usage_counter);
}

static void block_throttle_test_bio_init(struct block_throttle_test *ctx,
					 struct bio *bio,
					 struct completion *done,
					 unsigned int size, blk_opf_t opf)
{
	bio_init(bio, NULL, NULL, 0, opf);
	bio->bi_bdev = &ctx->bdev;
	bio->bi_blkg = &ctx->blkg;
	blkg_get(bio->bi_blkg);
	bio->bi_iter.bi_size = size;
	bio->bi_end_io = block_throttle_test_endio;
	bio->bi_private = done;
}

static void block_throttle_test_cancel(struct kunit *test,
				       struct block_throttle_test *ctx,
				       struct completion *done)
{
	unsigned long timeout =
		msecs_to_jiffies(BLOCK_THROTTLE_TEST_TIMEOUT_MS);

	blk_throtl_cancel_bios(&ctx->disk);
	KUNIT_EXPECT_TRUE(test, wait_for_completion_timeout(done, timeout));
}

static void block_throttle_test_unlimited(struct kunit *test)
{
	struct block_throttle_test *ctx;
	struct completion done;
	struct bio *bio;
	bool throttled;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	block_throttle_test_init(test, ctx);
	init_completion(&done);
	bio = &ctx->bio[0];
	block_throttle_test_bio_init(
		ctx, bio, &done, BLOCK_THROTTLE_TEST_BIO_SIZE, REQ_OP_WRITE);

	throttled = __blk_throtl_bio(bio);
	KUNIT_EXPECT_FALSE(test, throttled);
	KUNIT_EXPECT_TRUE(test, bio_flagged(bio, BIO_BPS_THROTTLED));
	KUNIT_EXPECT_EQ(test, 0, ctx->td.nr_queued[WRITE]);
	KUNIT_EXPECT_TRUE(test, list_empty(&ctx->tg.qnode_on_self[WRITE].node));
	KUNIT_EXPECT_TRUE(
		test, bio_list_empty(&ctx->tg.qnode_on_self[WRITE].bios_bps));
	KUNIT_EXPECT_TRUE(
		test, bio_list_empty(&ctx->tg.qnode_on_self[WRITE].bios_iops));
	block_throttle_test_exit(test, ctx);
}

static void block_throttle_test_bps_queue(struct kunit *test)
{
	struct block_throttle_test *ctx;
	struct completion done;
	struct bio *bio;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	block_throttle_test_init(test, ctx);
	ctx->tg.bps[WRITE] = 1;
	init_completion(&done);
	bio = &ctx->bio[0];
	block_throttle_test_bio_init(
		ctx, bio, &done, BLOCK_THROTTLE_TEST_BIO_SIZE, REQ_OP_WRITE);

	KUNIT_EXPECT_TRUE(test, __blk_throtl_bio(bio));
	KUNIT_EXPECT_EQ(test, 1, ctx->td.nr_queued[WRITE]);
	KUNIT_EXPECT_EQ(test, 1, ctx->tg.service_queue.nr_queued_bps[WRITE]);
	KUNIT_EXPECT_EQ(test, 0, ctx->tg.service_queue.nr_queued_iops[WRITE]);
	KUNIT_EXPECT_FALSE(test,
			   list_empty(&ctx->tg.qnode_on_self[WRITE].node));
	KUNIT_EXPECT_EQ(test, 1,
			bio_list_size(&ctx->tg.qnode_on_self[WRITE].bios_bps));

	block_throttle_test_cancel(test, ctx, &done);
	KUNIT_EXPECT_EQ(test, BLK_STS_IOERR, bio->bi_status);
	KUNIT_EXPECT_EQ(test, 0, ctx->td.nr_queued[WRITE]);
	KUNIT_EXPECT_EQ(test, 0, ctx->tg.service_queue.nr_queued_bps[WRITE]);
	KUNIT_EXPECT_TRUE(test, list_empty(&ctx->tg.qnode_on_self[WRITE].node));
	block_throttle_test_exit(test, ctx);
}

static void block_throttle_test_iops_queue(struct kunit *test)
{
	struct block_throttle_test *ctx;
	struct completion done;
	struct bio *bio;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	block_throttle_test_init(test, ctx);
	ctx->tg.iops[WRITE] = 1;
	init_completion(&done);
	bio = &ctx->bio[0];
	block_throttle_test_bio_init(
		ctx, bio, &done, BLOCK_THROTTLE_TEST_BIO_SIZE, REQ_OP_WRITE);

	KUNIT_EXPECT_TRUE(test, __blk_throtl_bio(bio));
	KUNIT_EXPECT_EQ(test, 1, ctx->td.nr_queued[WRITE]);
	KUNIT_EXPECT_EQ(test, 0, ctx->tg.service_queue.nr_queued_bps[WRITE]);
	KUNIT_EXPECT_EQ(test, 1, ctx->tg.service_queue.nr_queued_iops[WRITE]);
	KUNIT_EXPECT_EQ(test, 1,
			bio_list_size(&ctx->tg.qnode_on_self[WRITE].bios_iops));

	block_throttle_test_cancel(test, ctx, &done);
	KUNIT_EXPECT_EQ(test, BLK_STS_IOERR, bio->bi_status);
	KUNIT_EXPECT_EQ(test, 0, ctx->td.nr_queued[WRITE]);
	KUNIT_EXPECT_EQ(test, 0, ctx->tg.service_queue.nr_queued_iops[WRITE]);
	KUNIT_EXPECT_TRUE(test, list_empty(&ctx->tg.qnode_on_self[WRITE].node));
	block_throttle_test_exit(test, ctx);
}

static void block_throttle_test_root_bypass(struct kunit *test)
{
	struct block_throttle_test *ctx;
	struct completion done;
	struct bio *bio;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	block_throttle_test_init(test, ctx);
	ctx->tg.bps[WRITE] = 1;
	ctx->tg.iops[WRITE] = 1;
	init_completion(&done);
	bio = &ctx->bio[0];
	block_throttle_test_bio_init(ctx, bio, &done,
				     BLOCK_THROTTLE_TEST_BIO_SIZE,
				     REQ_OP_WRITE | REQ_META);

	KUNIT_EXPECT_FALSE(test, __blk_throtl_bio(bio));
	KUNIT_EXPECT_TRUE(test, bio_flagged(bio, BIO_BPS_THROTTLED));
	KUNIT_EXPECT_EQ(test, BLOCK_THROTTLE_TEST_BIO_SIZE,
			ctx->tg.bytes_disp[WRITE]);
	KUNIT_EXPECT_EQ(test, 0, ctx->td.nr_queued[WRITE]);
	KUNIT_EXPECT_TRUE(test, list_empty(&ctx->tg.qnode_on_self[WRITE].node));
	block_throttle_test_exit(test, ctx);
}

static void block_throttle_test_fifo(struct kunit *test)
{
	struct block_throttle_test *ctx;
	struct completion done[2];
	unsigned long timeout =
		msecs_to_jiffies(BLOCK_THROTTLE_TEST_TIMEOUT_MS);
	struct bio *first;
	struct bio *second;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	block_throttle_test_init(test, ctx);
	ctx->tg.bps[WRITE] = 1;
	init_completion(&done[0]);
	init_completion(&done[1]);
	first = &ctx->bio[0];
	second = &ctx->bio[1];
	block_throttle_test_bio_init(ctx, first, &done[0],
				     BLOCK_THROTTLE_TEST_BIO_SIZE,
				     REQ_OP_WRITE);
	block_throttle_test_bio_init(ctx, second, &done[1],
				     BLOCK_THROTTLE_TEST_BIO_SIZE,
				     REQ_OP_WRITE);

	KUNIT_EXPECT_TRUE(test, __blk_throtl_bio(first));
	KUNIT_EXPECT_TRUE(test, __blk_throtl_bio(second));
	KUNIT_EXPECT_EQ(test, 2, ctx->td.nr_queued[WRITE]);
	KUNIT_EXPECT_EQ(test, 2, ctx->tg.service_queue.nr_queued_bps[WRITE]);
	KUNIT_EXPECT_EQ(test, 2,
			bio_list_size(&ctx->tg.qnode_on_self[WRITE].bios_bps));

	blk_throtl_cancel_bios(&ctx->disk);
	KUNIT_EXPECT_TRUE(test, wait_for_completion_timeout(&done[0], timeout));
	KUNIT_EXPECT_TRUE(test, wait_for_completion_timeout(&done[1], timeout));
	KUNIT_EXPECT_EQ(test, BLK_STS_IOERR, first->bi_status);
	KUNIT_EXPECT_EQ(test, BLK_STS_IOERR, second->bi_status);
	KUNIT_EXPECT_EQ(test, 0, ctx->td.nr_queued[WRITE]);
	block_throttle_test_exit(test, ctx);
}

static void block_throttle_test_worker(struct work_struct *work)
{
	struct block_throttle_test_worker *worker;

	worker = container_of(work, struct block_throttle_test_worker, work);
	worker->throttled = __blk_throtl_bio(&worker->bio);
	complete(&worker->work_done);
}

static void block_throttle_test_concurrent(struct kunit *test)
{
	struct block_throttle_test *ctx;
	struct block_throttle_test_worker *workers;
	unsigned long timeout =
		msecs_to_jiffies(BLOCK_THROTTLE_TEST_TIMEOUT_MS);
	unsigned int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	block_throttle_test_init(test, ctx);
	ctx->tg.bps[WRITE] = 1;
	workers = kunit_kcalloc(test, BLOCK_THROTTLE_TEST_WORKERS,
				sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	for (index = 0; index < BLOCK_THROTTLE_TEST_WORKERS; index++) {
		workers[index].fixture = ctx;
		init_completion(&workers[index].bio_done);
		init_completion(&workers[index].work_done);
		block_throttle_test_bio_init(ctx, &workers[index].bio,
					     &workers[index].bio_done,
					     BLOCK_THROTTLE_TEST_BIO_SIZE,
					     REQ_OP_WRITE);
		INIT_WORK(&workers[index].work, block_throttle_test_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}

	for (index = 0; index < BLOCK_THROTTLE_TEST_WORKERS; index++) {
		KUNIT_ASSERT_TRUE(test,
				  wait_for_completion_timeout(
					  &workers[index].work_done, timeout));
		KUNIT_EXPECT_TRUE(test, workers[index].throttled);
	}

	KUNIT_EXPECT_EQ(test, BLOCK_THROTTLE_TEST_WORKERS,
			ctx->td.nr_queued[WRITE]);
	KUNIT_EXPECT_EQ(test, BLOCK_THROTTLE_TEST_WORKERS,
			ctx->tg.service_queue.nr_queued_bps[WRITE]);
	KUNIT_EXPECT_EQ(test, BLOCK_THROTTLE_TEST_WORKERS,
			bio_list_size(&ctx->tg.qnode_on_self[WRITE].bios_bps));

	blk_throtl_cancel_bios(&ctx->disk);
	for (index = 0; index < BLOCK_THROTTLE_TEST_WORKERS; index++) {
		KUNIT_ASSERT_TRUE(test,
				  wait_for_completion_timeout(
					  &workers[index].bio_done, timeout));
		KUNIT_EXPECT_EQ(test, BLK_STS_IOERR,
				workers[index].bio.bi_status);
	}

	KUNIT_EXPECT_EQ(test, 0, ctx->td.nr_queued[WRITE]);
	KUNIT_EXPECT_EQ(test, 0, ctx->tg.service_queue.nr_queued_bps[WRITE]);
	KUNIT_EXPECT_TRUE(test, list_empty(&ctx->tg.qnode_on_self[WRITE].node));
	block_throttle_test_exit(test, ctx);
}

#ifdef CONFIG_RUST_BLOCK_THROTTLE_STATE

static void block_throttle_test_reset_controls(void)
{
	rust_block_throttle_state_test_reset();
	rust_block_throttle_state_test_capture(true);
}

static void block_throttle_test_failure_recovery(struct kunit *test)
{
	struct throtl_grp *tg;
	struct gendisk disk = {};
	struct bio bio = {};
	struct timer_list timer = {};
	struct work_struct work = {};
	unsigned int stage;

	tg = kunit_kzalloc(test, sizeof(*tg), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, tg);

	for (stage = 0; stage < RUST_BLOCK_THROTTLE_TEST_CANCEL_BIOS + 1;
	     stage++) {
		block_throttle_test_reset_controls();
		rust_block_throttle_state_test_fail_next(stage);

		switch (stage) {
		case RUST_BLOCK_THROTTLE_TEST_PD_ALLOC:
			KUNIT_EXPECT_NULL(test,
					  throtl_pd_alloc(&disk, &blkcg_root,
							  GFP_KERNEL));
			break;
		case RUST_BLOCK_THROTTLE_TEST_PD_INIT:
			throtl_pd_init(&tg->pd);
			break;
		case RUST_BLOCK_THROTTLE_TEST_PD_ONLINE:
			throtl_pd_online(&tg->pd);
			break;
		case RUST_BLOCK_THROTTLE_TEST_PD_OFFLINE:
			throtl_pd_offline(&tg->pd);
			break;
		case RUST_BLOCK_THROTTLE_TEST_PD_FREE:
			throtl_pd_free(&tg->pd);
			break;
		case RUST_BLOCK_THROTTLE_TEST_QUEUE_INIT:
			KUNIT_EXPECT_EQ(test, -ENOMEM, blk_throtl_init(&disk));
			break;
		case RUST_BLOCK_THROTTLE_TEST_QUEUE_EXIT:
			blk_throtl_exit(&disk);
			break;
		case RUST_BLOCK_THROTTLE_TEST_CARRYOVER:
			tg_update_carryover(tg);
			break;
		case RUST_BLOCK_THROTTLE_TEST_CONF_UPDATE:
			tg_conf_updated(tg, false);
			break;
		case RUST_BLOCK_THROTTLE_TEST_BIO_ADMIT:
			KUNIT_EXPECT_FALSE(test, __blk_throtl_bio(&bio));
			break;
		case RUST_BLOCK_THROTTLE_TEST_PENDING_TIMER:
			throtl_pending_timer_fn(&timer);
			break;
		case RUST_BLOCK_THROTTLE_TEST_DISPATCH_WORK:
			blk_throtl_dispatch_work_fn(&work);
			break;
		case RUST_BLOCK_THROTTLE_TEST_CANCEL_BIOS:
			blk_throtl_cancel_bios(&disk);
			break;
		default:
			KUNIT_FAIL(test, "unknown throttle failure stage");
		}

		KUNIT_EXPECT_EQ(test, 1,
				rust_block_throttle_state_test_failure_count());
		KUNIT_EXPECT_EQ(test, 1,
				rust_block_throttle_state_test_count(stage));
		KUNIT_EXPECT_EQ(test, 1,
				rust_block_throttle_state_test_trace_count());
		KUNIT_EXPECT_EQ(test, stage,
				rust_block_throttle_state_test_trace_at(0));
	}
}

static void block_throttle_test_lifecycle(struct kunit *test)
{
	struct block_throttle_test *ctx;
	struct throtl_grp *tg;
	struct blkg_policy_data *pd;
	struct throtl_data *td;
	unsigned int plid = blkcg_policy_throtl.plid;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	block_throttle_test_init(test, ctx);
	ctx->blkg.parent = NULL;

	block_throttle_test_reset_controls();
	pd = throtl_pd_alloc(&ctx->disk, &blkcg_root, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, pd);
	tg = container_of(pd, struct throtl_grp, pd);
	tg->pd.blkg = &ctx->blkg;
	ctx->blkg.pd[plid] = pd;
	tg->td = &ctx->td;
	ctx->queue.td = &ctx->td;

	throtl_pd_init(pd);
	KUNIT_EXPECT_PTR_EQ(test, &ctx->td.service_queue,
			    tg->service_queue.parent_sq);
	KUNIT_EXPECT_PTR_EQ(test, &ctx->td, tg->td);
	throtl_pd_online(pd);
	KUNIT_EXPECT_FALSE(test,
			   tg->has_rules_bps[READ] || tg->has_rules_bps[WRITE]);
	KUNIT_EXPECT_FALSE(test, tg->has_rules_iops[READ]);
	KUNIT_EXPECT_FALSE(test, tg->has_rules_iops[WRITE]);
	throtl_pd_offline(pd);
	KUNIT_EXPECT_TRUE(test, tg->flags & THROTL_TG_CANCELING);
	throtl_pd_free(pd);
	ctx->blkg.pd[plid] = NULL;
	rcu_barrier();

	KUNIT_EXPECT_EQ(test, 1,
			rust_block_throttle_state_test_count(
				RUST_BLOCK_THROTTLE_TEST_PD_ALLOC));
	KUNIT_EXPECT_EQ(test, 1,
			rust_block_throttle_state_test_count(
				RUST_BLOCK_THROTTLE_TEST_PD_INIT));
	KUNIT_EXPECT_EQ(test, 1,
			rust_block_throttle_state_test_count(
				RUST_BLOCK_THROTTLE_TEST_PD_ONLINE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_block_throttle_state_test_count(
				RUST_BLOCK_THROTTLE_TEST_PD_OFFLINE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_block_throttle_state_test_count(
				RUST_BLOCK_THROTTLE_TEST_PD_FREE));
	KUNIT_EXPECT_EQ(test, 5, rust_block_throttle_state_test_trace_count());

	block_throttle_test_reset_controls();
	__clear_bit(plid, ctx->queue.blkcg_pols);
	ctx->queue.td = NULL;
	reinit_completion(&ctx->queue_released);
	KUNIT_ASSERT_EQ(test, 0, blk_throtl_init(&ctx->disk));
	td = ctx->queue.td;
	KUNIT_ASSERT_NOT_NULL(test, td);
	KUNIT_EXPECT_TRUE(test, blkcg_policy_enabled(&ctx->queue,
						     &blkcg_policy_throtl));
	/*
	 * blk_mq_freeze_queue() killed the initial usage reference and
	 * unfreeze resurrected it.  Complete the release bookkeeping before
	 * the fixture performs its final kill.
	 */
	reinit_completion(&ctx->queue_released);
	blk_throtl_exit(&ctx->disk);
	ctx->queue.td = NULL;
	__clear_bit(plid, ctx->queue.blkcg_pols);
	KUNIT_EXPECT_EQ(test, 1,
			rust_block_throttle_state_test_count(
				RUST_BLOCK_THROTTLE_TEST_QUEUE_INIT));
	KUNIT_EXPECT_EQ(test, 1,
			rust_block_throttle_state_test_count(
				RUST_BLOCK_THROTTLE_TEST_QUEUE_EXIT));
	KUNIT_EXPECT_EQ(test, 2, rust_block_throttle_state_test_trace_count());
	block_throttle_test_exit(test, ctx);
}

static void block_throttle_test_carryover_config(struct kunit *test)
{
	struct block_throttle_test *ctx;
	struct completion bio_done;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	block_throttle_test_init(test, ctx);
	ctx->tg.bps[READ] = HZ;
	ctx->tg.iops[READ] = HZ;
	ctx->tg.slice_start[READ] = jiffies - HZ;
	ctx->tg.bytes_disp[READ] = HZ / 2;
	ctx->tg.io_disp[READ] = 0;
	ctx->tg.service_queue.nr_queued_bps[READ] = 1;

	block_throttle_test_reset_controls();
	tg_update_carryover(&ctx->tg);
	KUNIT_EXPECT_LT(test, ctx->tg.bytes_disp[READ], 0);
	KUNIT_EXPECT_LE(test, ctx->tg.bytes_disp[READ], (long long)-(HZ / 2));
	KUNIT_EXPECT_LE(test, ctx->tg.io_disp[READ], -1);
	KUNIT_EXPECT_EQ(test, 1,
			rust_block_throttle_state_test_count(
				RUST_BLOCK_THROTTLE_TEST_CARRYOVER));

	tg_conf_updated(&ctx->tg, false);
	KUNIT_EXPECT_FALSE(test, ctx->tg.flags & THROTL_TG_PENDING);
	KUNIT_EXPECT_EQ(test, 1,
			rust_block_throttle_state_test_count(
				RUST_BLOCK_THROTTLE_TEST_CONF_UPDATE));
	ctx->tg.service_queue.nr_queued_bps[READ] = 0;
	init_completion(&bio_done);
	block_throttle_test_bio_init(ctx, &ctx->bio[0], &bio_done, 1,
				     REQ_OP_READ);
	KUNIT_EXPECT_FALSE(test, __blk_throtl_bio(&ctx->bio[0]));
	KUNIT_EXPECT_LT(test, ctx->tg.io_disp[READ], 0);
	KUNIT_EXPECT_EQ(test, 1,
			rust_block_throttle_state_test_count(
				RUST_BLOCK_THROTTLE_TEST_BIO_ADMIT));
	KUNIT_EXPECT_EQ(test, 3, rust_block_throttle_state_test_trace_count());
	KUNIT_EXPECT_EQ(test, RUST_BLOCK_THROTTLE_TEST_CARRYOVER,
			rust_block_throttle_state_test_trace_at(0));
	KUNIT_EXPECT_EQ(test, RUST_BLOCK_THROTTLE_TEST_CONF_UPDATE,
			rust_block_throttle_state_test_trace_at(1));
	KUNIT_EXPECT_EQ(test, RUST_BLOCK_THROTTLE_TEST_BIO_ADMIT,
			rust_block_throttle_state_test_trace_at(2));
	block_throttle_test_exit(test, ctx);
}

static void block_throttle_test_pending_dispatch(struct kunit *test)
{
	struct block_throttle_test *ctx;
	struct throtl_qnode *qn;
	struct bio *bio;
	struct completion bio_done;
	unsigned long timeout =
		msecs_to_jiffies(BLOCK_THROTTLE_TEST_TIMEOUT_MS);

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	block_throttle_test_init(test, ctx);
	timer_setup(&ctx->td.service_queue.pending_timer,
		    throtl_pending_timer_fn, 0);

	init_completion(&bio_done);
	bio = &ctx->bio[0];
	block_throttle_test_bio_init(ctx, bio, &bio_done,
				     BLOCK_THROTTLE_TEST_BIO_SIZE,
				     REQ_OP_WRITE);
	bio_set_flag(bio, BIO_BPS_THROTTLED);

	qn = &ctx->tg.qnode_on_self[READ];
	bio_list_add(&qn->bios_iops, bio);
	list_add_tail(&qn->node, &ctx->tg.service_queue.queued[READ]);
	ctx->tg.service_queue.nr_queued_iops[READ] = 1;
	blkg_get(&ctx->blkg);
	ctx->td.nr_queued[READ] = 1;
	ctx->tg.disptime = jiffies;
	ctx->tg.flags = THROTL_TG_PENDING;
	rb_link_node(&ctx->tg.rb_node, NULL,
		     &ctx->td.service_queue.pending_tree.rb_root.rb_node);
	rb_insert_color_cached(&ctx->tg.rb_node,
			       &ctx->td.service_queue.pending_tree, true);
	ctx->td.service_queue.nr_pending = 1;
	ctx->td.service_queue.first_pending_disptime = jiffies;

	block_throttle_test_reset_controls();
	throtl_pending_timer_fn(&ctx->td.service_queue.pending_timer);
	KUNIT_ASSERT_TRUE(test,
			  wait_for_completion_timeout(&bio_done, timeout));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->submits));
	KUNIT_EXPECT_EQ(test, 0, bio->bi_status);
	KUNIT_EXPECT_EQ(test, 0, ctx->td.nr_queued[READ]);
	KUNIT_EXPECT_EQ(test, 0, ctx->td.service_queue.nr_queued_iops[READ]);
	KUNIT_EXPECT_TRUE(test,
			  list_empty(&ctx->tg.qnode_on_parent[READ].node));
	KUNIT_EXPECT_EQ(test, 2, rust_block_throttle_state_test_trace_count());
	KUNIT_EXPECT_EQ(test, RUST_BLOCK_THROTTLE_TEST_PENDING_TIMER,
			rust_block_throttle_state_test_trace_at(0));
	KUNIT_EXPECT_EQ(test, RUST_BLOCK_THROTTLE_TEST_DISPATCH_WORK,
			rust_block_throttle_state_test_trace_at(1));
	block_throttle_test_exit(test, ctx);
}

#endif /* CONFIG_RUST_BLOCK_THROTTLE_STATE */

static struct kunit_case block_throttle_state_test_cases[] = {
	KUNIT_CASE(block_throttle_test_unlimited),
	KUNIT_CASE(block_throttle_test_bps_queue),
	KUNIT_CASE(block_throttle_test_iops_queue),
	KUNIT_CASE(block_throttle_test_root_bypass),
	KUNIT_CASE(block_throttle_test_fifo),
	KUNIT_CASE(block_throttle_test_concurrent),
#ifdef CONFIG_RUST_BLOCK_THROTTLE_STATE
	KUNIT_CASE(block_throttle_test_failure_recovery),
	KUNIT_CASE(block_throttle_test_lifecycle),
	KUNIT_CASE(block_throttle_test_carryover_config),
	KUNIT_CASE(block_throttle_test_pending_dispatch),
#endif /* CONFIG_RUST_BLOCK_THROTTLE_STATE */
	{}
};

static struct kunit_suite block_throttle_state_test_suite = {
	.name = "block_throttle_state",
	.test_cases = block_throttle_state_test_cases,
};

kunit_test_suite(block_throttle_state_test_suite);
