// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/blk-merge-state-rust.h>
#include <linux/blk-mq.h>
#include <linux/blkdev.h>
#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/limits.h>
#include <linux/mm.h>

#include "../../block/blk.h"
#include "../../block/blk-mq-sched.h"
#include "../../block/elevator.h"

#define REQUEST_MERGE_WORKERS 4
#define REQUEST_MERGE_ITERATIONS 256
#define REQUEST_MERGE_TIMEOUT (5 * HZ)

struct request_merge_test {
	struct request_queue q;
	struct elevator_queue elevator;
	struct elevator_type type;
	struct request req;
	struct bio req_bio;
	struct bio candidate;
	struct bio_vec req_vec;
	struct bio_vec candidate_vec;
	struct page *pages[2];
	bool allow_merge;
};

static void request_merge_queue_init(struct request_merge_test *ctx)
{
	memset(ctx, 0, sizeof(*ctx));
	ctx->q.limits.logical_block_size = 512;
	ctx->q.limits.physical_block_size = 512;
	ctx->q.limits.max_segments = 16;
	ctx->q.limits.max_segment_size = PAGE_SIZE;
	ctx->q.limits.seg_boundary_mask = ULONG_MAX;
	ctx->q.limits.max_fast_segment_size = UINT_MAX;
	ctx->q.limits.max_sectors = 1024;
	ctx->q.limits.max_hw_sectors = 1024;
	ctx->q.limits.max_discard_segments = 2;
	ctx->q.elevator = &ctx->elevator;
	ctx->elevator.type = &ctx->type;
	ctx->type.elevator_name = "request-merge-test";
}

static void request_merge_bio_init(struct bio *bio, struct bio_vec *vec,
				   struct page *page, unsigned int op,
				   sector_t sector)
{
	memset(bio, 0, sizeof(*bio));
	bio->bi_opf = op;
	bio->bi_iter.bi_sector = sector;
	bio->bi_iter.bi_size = 512;
	bio->bi_vcnt = 1;
	bio->bi_max_vecs = 1;
	bio->bi_io_vec = vec;
	*vec = (struct bio_vec){
		.bv_page = page,
		.bv_len = 512,
		.bv_offset = 0,
	};
}

static struct request_merge_test *
request_merge_context_alloc(struct kunit *test, sector_t req_sector,
			    sector_t bio_sector)
{
	struct request_merge_test *ctx;

	ctx = kzalloc_obj(*ctx);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	request_merge_queue_init(ctx);
	ctx->pages[0] = alloc_page(GFP_KERNEL);
	ctx->pages[1] = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx->pages[0]);
	KUNIT_ASSERT_NOT_NULL(test, ctx->pages[1]);

	request_merge_bio_init(&ctx->req_bio, &ctx->req_vec, ctx->pages[0],
			       REQ_OP_WRITE, req_sector);
	request_merge_bio_init(&ctx->candidate, &ctx->candidate_vec,
			       ctx->pages[1], REQ_OP_WRITE, bio_sector);

	ctx->req.q = &ctx->q;
	ctx->req.cmd_flags = REQ_OP_WRITE;
	ctx->req.__sector = req_sector;
	ctx->req.__data_len = 512;
	ctx->req.bio = &ctx->req_bio;
	ctx->req.biotail = &ctx->req_bio;
	ctx->req.nr_phys_segments = 1;
	return ctx;
}

static void request_merge_context_exit(struct request_merge_test *ctx)
{
	__free_page(ctx->pages[0]);
	__free_page(ctx->pages[1]);
	kfree(ctx);
}

static bool request_merge_allow_cb(struct request_queue *q, struct request *rq,
				   struct bio *bio)
{
	struct request_merge_test *ctx =
		container_of(q, struct request_merge_test, q);

	return ctx->allow_merge;
}

static int request_merge_select_cb(struct request_queue *q, struct request **rq,
				   struct bio *bio)
{
	struct request_merge_test *ctx =
		container_of(q, struct request_merge_test, q);

	*rq = &ctx->req;
	return ELEVATOR_FRONT_MERGE;
}

static void request_merge_eligibility(struct kunit *test)
{
	struct request_merge_test *ctx;

	ctx = request_merge_context_alloc(test, 8, 9);
	KUNIT_EXPECT_TRUE(test, blk_rq_merge_ok(&ctx->req, &ctx->candidate));

	ctx->candidate.bi_opf |= REQ_NOMERGE;
	KUNIT_EXPECT_FALSE(test, blk_rq_merge_ok(&ctx->req, &ctx->candidate));
	ctx->candidate.bi_opf &= ~REQ_NOMERGE;

	ctx->req.cmd_flags = REQ_OP_FLUSH;
	KUNIT_EXPECT_FALSE(test, blk_rq_merge_ok(&ctx->req, &ctx->candidate));
	ctx->req.cmd_flags = REQ_OP_WRITE;

	ctx->candidate.bi_opf = REQ_OP_READ;
	KUNIT_EXPECT_FALSE(test, blk_rq_merge_ok(&ctx->req, &ctx->candidate));
	ctx->candidate.bi_opf = REQ_OP_WRITE;

	ctx->candidate.bi_write_hint = 1;
	KUNIT_EXPECT_FALSE(test, blk_rq_merge_ok(&ctx->req, &ctx->candidate));
	ctx->candidate.bi_write_hint = 0;

	ctx->candidate.bi_opf |= REQ_ATOMIC;
	KUNIT_EXPECT_FALSE(test, blk_rq_merge_ok(&ctx->req, &ctx->candidate));
	ctx->candidate.bi_opf &= ~REQ_ATOMIC;

	KUNIT_EXPECT_TRUE(test, blk_rq_merge_ok(&ctx->req, &ctx->candidate));
	request_merge_context_exit(ctx);
}

static void request_merge_type(struct kunit *test)
{
	struct request_merge_test *ctx;

	ctx = request_merge_context_alloc(test, 8, 9);
	KUNIT_EXPECT_EQ(test, ELEVATOR_BACK_MERGE,
			blk_try_merge(&ctx->req, &ctx->candidate));

	ctx->candidate.bi_iter.bi_sector = 7;
	KUNIT_EXPECT_EQ(test, ELEVATOR_FRONT_MERGE,
			blk_try_merge(&ctx->req, &ctx->candidate));

	ctx->candidate.bi_iter.bi_sector = 20;
	KUNIT_EXPECT_EQ(test, ELEVATOR_NO_MERGE,
			blk_try_merge(&ctx->req, &ctx->candidate));

	ctx->req.cmd_flags = REQ_OP_DISCARD;
	ctx->candidate.bi_opf = REQ_OP_DISCARD;
	KUNIT_EXPECT_EQ(test, ELEVATOR_DISCARD_MERGE,
			blk_try_merge(&ctx->req, &ctx->candidate));
	request_merge_context_exit(ctx);
}

static void request_merge_elevator_eligibility(struct kunit *test)
{
	struct request_merge_test *ctx;

	ctx = request_merge_context_alloc(test, 8, 9);
	ctx->type.ops.allow_merge = request_merge_allow_cb;
	ctx->allow_merge = true;
	KUNIT_EXPECT_TRUE(test, elv_bio_merge_ok(&ctx->req, &ctx->candidate));

	ctx->allow_merge = false;
	KUNIT_EXPECT_FALSE(test, elv_bio_merge_ok(&ctx->req, &ctx->candidate));
	request_merge_context_exit(ctx);
}

static void request_merge_elevator_select(struct kunit *test)
{
	struct request_merge_test *ctx;
	struct request *selected = NULL;

	ctx = request_merge_context_alloc(test, 8, 9);
	ctx->q.last_merge = &ctx->req;
	KUNIT_EXPECT_EQ(test, ELEVATOR_BACK_MERGE,
			elv_merge(&ctx->q, &selected, &ctx->candidate));
	KUNIT_EXPECT_PTR_EQ(test, &ctx->req, selected);

	ctx->q.last_merge = NULL;
	ctx->type.ops.request_merge = request_merge_select_cb;
	KUNIT_EXPECT_EQ(test, ELEVATOR_FRONT_MERGE,
			elv_merge(&ctx->q, &selected, &ctx->candidate));
	KUNIT_EXPECT_PTR_EQ(test, &ctx->req, selected);

	ctx->q.last_merge = NULL;
	ctx->type.ops.request_merge = NULL;
	set_bit(QUEUE_FLAG_NOMERGES, &ctx->q.queue_flags);
	KUNIT_EXPECT_EQ(test, ELEVATOR_NO_MERGE,
			elv_merge(&ctx->q, &selected, &ctx->candidate));
	request_merge_context_exit(ctx);
}

static void request_merge_plug(struct kunit *test)
{
	struct request_merge_test *ctx;
	struct blk_plug plug = {};
	struct blk_plug *saved_plug;

	ctx = request_merge_context_alloc(test, 8, 9);
	plug.mq_list.head = &ctx->req;
	plug.mq_list.tail = &ctx->req;
	ctx->req.rq_next = NULL;
	saved_plug = current->plug;
	current->plug = &plug;

	KUNIT_EXPECT_TRUE(test,
			  blk_attempt_plug_merge(&ctx->q, &ctx->candidate, 1));
	KUNIT_EXPECT_PTR_EQ(test, &ctx->candidate, ctx->req.biotail);
	KUNIT_EXPECT_EQ(test, 1024U, ctx->req.__data_len);

	current->plug = saved_plug;
	request_merge_context_exit(ctx);
}

static void request_merge_list(struct kunit *test)
{
	struct request_merge_test *ctx;
	struct list_head list;

	ctx = request_merge_context_alloc(test, 8, 9);
	INIT_LIST_HEAD(&list);
	list_add_tail(&ctx->req.queuelist, &list);
	KUNIT_EXPECT_TRUE(test, blk_bio_list_merge(&ctx->q, &list,
						   &ctx->candidate, 1));
	KUNIT_EXPECT_PTR_EQ(test, &ctx->candidate, ctx->req.biotail);
	list_del_init(&ctx->req.queuelist);
	request_merge_context_exit(ctx);
}

static void request_merge_sched(struct kunit *test)
{
	struct request_merge_test *ctx;
	struct request *merged = NULL;

	ctx = request_merge_context_alloc(test, 8, 7);
	ctx->q.last_merge = &ctx->req;
	KUNIT_EXPECT_TRUE(test, blk_mq_sched_try_merge(&ctx->q, &ctx->candidate,
						       1, &merged));
	KUNIT_EXPECT_NULL(test, merged);
	KUNIT_EXPECT_PTR_EQ(test, &ctx->candidate, ctx->req.bio);
	KUNIT_EXPECT_EQ(test, 7U, ctx->req.__sector);
	KUNIT_EXPECT_EQ(test, 1024U, ctx->req.__data_len);
	request_merge_context_exit(ctx);
}

struct request_merge_worker {
	struct completion done;
	unsigned int errors;
};

static int request_merge_worker_thread(void *data)
{
	struct request_merge_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < REQUEST_MERGE_ITERATIONS; iteration++) {
		struct request req = {
			.cmd_flags = REQ_OP_WRITE,
			.__sector = 8,
			.__data_len = 512,
		};
		struct bio bio = {
			.bi_opf = REQ_OP_WRITE,
			.bi_iter = {
				.bi_sector = 9,
				.bi_size = 512,
			},
		};

		if (blk_try_merge(&req, &bio) != ELEVATOR_BACK_MERGE)
			worker->errors++;
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void request_merge_concurrent(struct kunit *test)
{
	struct request_merge_worker workers[REQUEST_MERGE_WORKERS] = {};
	struct task_struct *tasks[REQUEST_MERGE_WORKERS] = {};
	bool timed_out = false;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(request_merge_worker_thread,
					   &workers[index], "rq-merge-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 REQUEST_MERGE_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, workers[index].errors);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_BLOCK_REQUEST_MERGE_STATE
enum request_merge_test_stage {
	RM_ELIGIBILITY = RUST_REQUEST_MERGE_TEST_ELIGIBILITY,
	RM_TYPE = RUST_REQUEST_MERGE_TEST_TYPE,
	RM_ELEVATOR_ELIGIBILITY = RUST_REQUEST_MERGE_TEST_ELEVATOR_ELIGIBILITY,
	RM_ELEVATOR_SELECT = RUST_REQUEST_MERGE_TEST_ELEVATOR_SELECT,
	RM_PLUG = RUST_REQUEST_MERGE_TEST_PLUG,
	RM_LIST = RUST_REQUEST_MERGE_TEST_LIST,
	RM_SCHED = RUST_REQUEST_MERGE_TEST_SCHED,
};

static void request_merge_fail_next(u32 stage)
{
	rust_request_merge_test_fail_next(stage);
}

static u32 request_merge_count(u32 stage)
{
	return rust_request_merge_test_count(stage);
}

static int request_merge_simulate_failure(u32 stage)
{
	return rust_request_merge_test_simulate_failure(stage);
}

static void request_merge_native_failures(struct kunit *test)
{
	struct request_merge_test *ctx;
	struct request *selected = NULL;

	ctx = request_merge_context_alloc(test, 8, 9);
	rust_request_merge_test_reset();

	request_merge_fail_next(RM_ELIGIBILITY);
	KUNIT_EXPECT_FALSE(test, blk_rq_merge_ok(&ctx->req, &ctx->candidate));
	KUNIT_EXPECT_EQ(test, 1U, rust_request_merge_test_failure_count());

	request_merge_fail_next(RM_TYPE);
	KUNIT_EXPECT_EQ(test, ELEVATOR_NO_MERGE,
			blk_try_merge(&ctx->req, &ctx->candidate));
	KUNIT_EXPECT_EQ(test, 2U, rust_request_merge_test_failure_count());

	request_merge_fail_next(RM_ELEVATOR_ELIGIBILITY);
	KUNIT_EXPECT_FALSE(test, elv_bio_merge_ok(&ctx->req, &ctx->candidate));
	KUNIT_EXPECT_EQ(test, 3U, rust_request_merge_test_failure_count());

	request_merge_fail_next(RM_ELEVATOR_SELECT);
	KUNIT_EXPECT_EQ(test, ELEVATOR_NO_MERGE,
			elv_merge(&ctx->q, &selected, &ctx->candidate));
	KUNIT_EXPECT_EQ(test, 4U, rust_request_merge_test_failure_count());

	request_merge_fail_next(RM_PLUG);
	KUNIT_EXPECT_FALSE(test,
			   blk_attempt_plug_merge(&ctx->q, &ctx->candidate, 1));
	KUNIT_EXPECT_EQ(test, 5U, rust_request_merge_test_failure_count());

	request_merge_fail_next(RM_LIST);
	KUNIT_EXPECT_FALSE(test, blk_bio_list_merge(&ctx->q, NULL,
						    &ctx->candidate, 1));
	KUNIT_EXPECT_EQ(test, 6U, rust_request_merge_test_failure_count());

	request_merge_fail_next(RM_SCHED);
	KUNIT_EXPECT_FALSE(test,
			   blk_mq_sched_try_merge(&ctx->q, &ctx->candidate, 1,
						  &selected));
	KUNIT_EXPECT_EQ(test, 7U, rust_request_merge_test_failure_count());

	request_merge_fail_next(RM_PLUG);
	KUNIT_EXPECT_EQ(test, 0, request_merge_simulate_failure(RM_PLUG));
	KUNIT_EXPECT_EQ(test, -EINVAL, request_merge_simulate_failure(99));
	rust_request_merge_test_reset();
	request_merge_context_exit(ctx);
}

static void request_merge_stage_counts(struct kunit *test)
{
	struct request_merge_test *ctx;
	struct request *selected = NULL;
	struct list_head list;
	struct blk_plug plug = {};
	struct blk_plug *saved_plug;

	rust_request_merge_test_reset();
	ctx = request_merge_context_alloc(test, 8, 9);
	KUNIT_EXPECT_TRUE(test, blk_rq_merge_ok(&ctx->req, &ctx->candidate));
	KUNIT_EXPECT_EQ(test, 1U, request_merge_count(RM_ELIGIBILITY));
	KUNIT_EXPECT_EQ(test, ELEVATOR_BACK_MERGE,
			blk_try_merge(&ctx->req, &ctx->candidate));
	KUNIT_EXPECT_EQ(test, 1U, request_merge_count(RM_TYPE));
	KUNIT_EXPECT_TRUE(test, elv_bio_merge_ok(&ctx->req, &ctx->candidate));
	KUNIT_EXPECT_EQ(test, 1U, request_merge_count(RM_ELEVATOR_ELIGIBILITY));
	ctx->q.last_merge = &ctx->req;
	KUNIT_EXPECT_EQ(test, ELEVATOR_BACK_MERGE,
			elv_merge(&ctx->q, &selected, &ctx->candidate));
	KUNIT_EXPECT_EQ(test, 1U, request_merge_count(RM_ELEVATOR_SELECT));
	request_merge_context_exit(ctx);

	ctx = request_merge_context_alloc(test, 8, 9);
	plug.mq_list.head = &ctx->req;
	plug.mq_list.tail = &ctx->req;
	ctx->req.rq_next = NULL;
	saved_plug = current->plug;
	current->plug = &plug;
	KUNIT_EXPECT_TRUE(test,
			  blk_attempt_plug_merge(&ctx->q, &ctx->candidate, 1));
	KUNIT_EXPECT_EQ(test, 1U, request_merge_count(RM_PLUG));
	current->plug = saved_plug;
	request_merge_context_exit(ctx);

	ctx = request_merge_context_alloc(test, 8, 9);
	INIT_LIST_HEAD(&list);
	list_add_tail(&ctx->req.queuelist, &list);
	KUNIT_EXPECT_TRUE(test, blk_bio_list_merge(&ctx->q, &list,
						   &ctx->candidate, 1));
	KUNIT_EXPECT_EQ(test, 1U, request_merge_count(RM_LIST));
	list_del_init(&ctx->req.queuelist);
	request_merge_context_exit(ctx);

	ctx = request_merge_context_alloc(test, 8, 7);
	ctx->q.last_merge = &ctx->req;
	KUNIT_EXPECT_TRUE(test, blk_mq_sched_try_merge(&ctx->q, &ctx->candidate,
						       1, &selected));
	KUNIT_EXPECT_EQ(test, 1U, request_merge_count(RM_SCHED));
	request_merge_context_exit(ctx);
	rust_request_merge_test_reset();
}
#endif

static struct kunit_case request_merge_test_cases[] = {
	KUNIT_CASE(request_merge_eligibility),
	KUNIT_CASE(request_merge_type),
	KUNIT_CASE(request_merge_elevator_eligibility),
	KUNIT_CASE(request_merge_elevator_select),
	KUNIT_CASE(request_merge_plug),
	KUNIT_CASE(request_merge_list),
	KUNIT_CASE(request_merge_sched),
	KUNIT_CASE(request_merge_concurrent),
#ifdef CONFIG_RUST_BLOCK_REQUEST_MERGE_STATE
	KUNIT_CASE(request_merge_native_failures),
	KUNIT_CASE(request_merge_stage_counts),
#endif
	{}
};

static struct kunit_suite request_merge_test_suite = {
	.name = "request_merge_state",
	.test_cases = request_merge_test_cases,
};

kunit_test_suite(request_merge_test_suite);

MODULE_DESCRIPTION("KUnit tests for block request merge state");
MODULE_LICENSE("GPL");
