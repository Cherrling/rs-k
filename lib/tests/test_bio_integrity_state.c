// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/bio-integrity-state-rust.h>
#include <linux/bio-integrity.h>
#include <linux/bio.h>
#include <linux/blkdev.h>
#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/uio.h>

#define BIO_INTEGRITY_WORKERS 4
#define BIO_INTEGRITY_ITERATIONS 64
#define BIO_INTEGRITY_TIMEOUT (5 * HZ)

struct bio_integrity_context {
	struct request_queue queue;
	struct gendisk disk;
	struct block_device bdev;
	struct bio bio;
	struct bio_integrity_payload bip;
	struct bio_vec bvecs[4];
};

static void bio_integrity_context_init(struct bio_integrity_context *ctx,
				       unsigned int op, unsigned int size)
{
	memset(ctx, 0, sizeof(*ctx));
	ctx->queue.limits.integrity.metadata_size = 8;
	ctx->queue.limits.integrity.pi_tuple_size = 8;
	ctx->queue.limits.integrity.interval_exp = SECTOR_SHIFT;
	ctx->queue.limits.max_integrity_segments = 4;
	ctx->queue.limits.max_hw_sectors = 1024;
	ctx->disk.queue = &ctx->queue;
	ctx->bdev.bd_disk = &ctx->disk;
	ctx->bdev.bd_queue = &ctx->queue;
	ctx->bio.bi_bdev = &ctx->bdev;
	ctx->bio.bi_opf = op;
	ctx->bio.bi_iter.bi_size = size;
}

static struct bio_integrity_context *
bio_integrity_context_alloc(unsigned int op, unsigned int size)
{
	struct bio_integrity_context *ctx;

	ctx = kzalloc_obj(*ctx);
	if (ctx)
		bio_integrity_context_init(ctx, op, size);
	return ctx;
}

static void bio_integrity_action_case(struct kunit *test)
{
	struct bio_integrity_context *ctx;

	ctx = bio_integrity_context_alloc(REQ_OP_READ, 512);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	KUNIT_EXPECT_EQ(test, BI_ACT_BUFFER | BI_ACT_CHECK,
			bio_integrity_action(&ctx->bio));

	ctx->bio.bi_opf = REQ_OP_WRITE;
	KUNIT_EXPECT_EQ(test, BI_ACT_BUFFER | BI_ACT_CHECK,
			bio_integrity_action(&ctx->bio));
	ctx->bio.bi_iter.bi_size = 0;
	KUNIT_EXPECT_EQ(test, 0, bio_integrity_action(&ctx->bio));

	ctx->queue.limits.integrity.flags = BLK_INTEGRITY_NOVERIFY;
	ctx->bio.bi_opf = REQ_OP_READ;
	ctx->bio.bi_iter.bi_size = 512;
	KUNIT_EXPECT_EQ(test, 0, bio_integrity_action(&ctx->bio));
	ctx->queue.limits.integrity.pi_tuple_size = 4;
	KUNIT_EXPECT_EQ(test, BI_ACT_BUFFER, bio_integrity_action(&ctx->bio));

	ctx->queue.limits.integrity.flags = BLK_INTEGRITY_NOGENERATE;
	ctx->queue.limits.integrity.pi_tuple_size = 8;
	ctx->bio.bi_opf = REQ_OP_WRITE;
	KUNIT_EXPECT_EQ(test, 0, bio_integrity_action(&ctx->bio));
	ctx->queue.limits.integrity.pi_tuple_size = 4;
	KUNIT_EXPECT_EQ(test, BI_ACT_BUFFER | BI_ACT_ZERO,
			bio_integrity_action(&ctx->bio));
	kfree(ctx);
}

static void bio_integrity_payload_case(struct kunit *test)
{
	struct bio_integrity_context *ctx;
	struct bio_integrity_payload *bip;
	struct page *first;
	struct page *second;

	ctx = bio_integrity_context_alloc(REQ_OP_WRITE, 1024);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	first = alloc_page(GFP_KERNEL);
	second = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);

	bip = bio_integrity_alloc(&ctx->bio, GFP_KERNEL, 4);
	KUNIT_ASSERT_FALSE(test, IS_ERR(bip));
	KUNIT_EXPECT_PTR_EQ(test, bip, ctx->bio.bi_integrity);
	KUNIT_EXPECT_TRUE(test, ctx->bio.bi_opf & REQ_INTEGRITY);
	KUNIT_EXPECT_EQ(test, 8,
			bio_integrity_add_page(&ctx->bio, first, 8, 0));
	KUNIT_EXPECT_EQ(test, 8,
			bio_integrity_add_page(&ctx->bio, second, 8, 0));
	KUNIT_EXPECT_EQ(test, 2U, bip->bip_vcnt);
	KUNIT_EXPECT_EQ(test, 16U, bip->bip_iter.bi_size);

	ctx->bio.bi_iter.bi_size = 512;
	bio_integrity_trim(&ctx->bio);
	KUNIT_EXPECT_EQ(test, 8U, bip->bip_iter.bi_size);
	bio_integrity_advance(&ctx->bio, 512);
	KUNIT_EXPECT_EQ(test, 1U, bip->bip_iter.bi_sector);
	KUNIT_EXPECT_EQ(test, 0U, bip->bip_iter.bi_size);

	bio_integrity_free(&ctx->bio);
	KUNIT_EXPECT_NULL(test, ctx->bio.bi_integrity);
	KUNIT_EXPECT_FALSE(test, ctx->bio.bi_opf & REQ_INTEGRITY);
	__free_page(first);
	__free_page(second);
	kfree(ctx);
}

static void bio_integrity_default_case(struct kunit *test)
{
	struct bio_integrity_context *ctx;

	ctx = bio_integrity_context_alloc(REQ_OP_WRITE, 512);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	ctx->bio.bi_iter.bi_sector = 42;
	ctx->queue.limits.integrity.csum_type = BLK_INTEGRITY_CSUM_CRC;
	ctx->queue.limits.integrity.flags = BLK_INTEGRITY_REF_TAG;
	bio_integrity_init(&ctx->bio, &ctx->bip, ctx->bvecs, 4);
	bio_integrity_setup_default(&ctx->bio);

	KUNIT_EXPECT_EQ(test, 42U, ctx->bip.bip_iter.bi_sector);
	KUNIT_EXPECT_TRUE(test, ctx->bip.bip_flags & BIP_CHECK_GUARD);
	KUNIT_EXPECT_TRUE(test, ctx->bip.bip_flags & BIP_CHECK_REFTAG);
	KUNIT_EXPECT_FALSE(test, ctx->bip.bip_flags & BIP_IP_CHECKSUM);
	kfree(ctx);
}

static void bio_integrity_map_iter_case(struct kunit *test)
{
	struct bio_integrity_context *ctx;
	struct bio_vec bvec;
	struct uio_meta meta = {
		.flags = IO_INTEGRITY_CHK_GUARD | IO_INTEGRITY_CHK_APPTAG,
		.app_tag = 0x1234,
		.seed = 7,
	};
	struct page *page;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	ctx = bio_integrity_context_alloc(REQ_OP_READ, 1024);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	bvec = (struct bio_vec){
		.bv_page = page,
		.bv_len = 16,
		.bv_offset = 0,
	};
	iov_iter_bvec(&meta.iter, ITER_SOURCE, &bvec, 1, 16);

	KUNIT_EXPECT_EQ(test, 0, bio_integrity_map_iter(&ctx->bio, &meta));
	KUNIT_EXPECT_EQ(test, 16U, ctx->bio.bi_integrity->bip_iter.bi_size);
	KUNIT_EXPECT_EQ(test, 7U, ctx->bio.bi_integrity->bip_iter.bi_sector);
	KUNIT_EXPECT_EQ(test, 0x1234U, ctx->bio.bi_integrity->app_tag);
	KUNIT_EXPECT_TRUE(test,
			  ctx->bio.bi_integrity->bip_flags & BIP_CHECK_GUARD);
	KUNIT_EXPECT_TRUE(test,
			  ctx->bio.bi_integrity->bip_flags & BIP_CHECK_APPTAG);
	KUNIT_EXPECT_EQ(test, 9U, meta.seed);

	bio_integrity_free(&ctx->bio);
	kfree(ctx);
	__free_page(page);
}

static void bio_integrity_clone_case(struct kunit *test)
{
	struct bio_integrity_context *src;
	struct bio_integrity_context *dst;

	src = bio_integrity_context_alloc(REQ_OP_READ, 1024);
	dst = bio_integrity_context_alloc(REQ_OP_READ, 1024);
	KUNIT_ASSERT_NOT_NULL(test, src);
	KUNIT_ASSERT_NOT_NULL(test, dst);
	bio_integrity_init(&src->bio, &src->bip, src->bvecs, 4);
	src->bip.bip_iter.bi_sector = 11;
	src->bip.bip_iter.bi_size = 16;
	src->bip.bip_flags = BIP_CHECK_GUARD | BIP_COPY_USER;
	src->bip.app_tag = 0x55aa;

	KUNIT_EXPECT_EQ(test, 0,
			bio_integrity_clone(&dst->bio, &src->bio, GFP_KERNEL));
	KUNIT_EXPECT_PTR_EQ(test, src->bip.bip_vec,
			    dst->bio.bi_integrity->bip_vec);
	KUNIT_EXPECT_EQ(test, 11U, dst->bio.bi_integrity->bip_iter.bi_sector);
	KUNIT_EXPECT_EQ(test, 0x55aaU, dst->bio.bi_integrity->app_tag);
	KUNIT_EXPECT_TRUE(test,
			  dst->bio.bi_integrity->bip_flags & BIP_CHECK_GUARD);
	KUNIT_EXPECT_FALSE(test,
			   dst->bio.bi_integrity->bip_flags & BIP_COPY_USER);

	bio_integrity_free(&dst->bio);
	kfree(src);
	kfree(dst);
}

static void bio_integrity_auto_case(struct kunit *test)
{
	struct bio_integrity_context *ctx;

	ctx = bio_integrity_context_alloc(REQ_OP_READ, 512);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	bio_integrity_prep(&ctx->bio, BI_ACT_BUFFER | BI_ACT_ZERO);
	KUNIT_ASSERT_NOT_NULL(test, ctx->bio.bi_integrity);
	KUNIT_EXPECT_TRUE(test, ctx->bio.bi_integrity->bip_flags &
					BIP_BLOCK_INTEGRITY);
	KUNIT_EXPECT_TRUE(test, __bio_integrity_endio(&ctx->bio));
	KUNIT_EXPECT_NULL(test, ctx->bio.bi_integrity);
	KUNIT_EXPECT_FALSE(test, ctx->bio.bi_opf & REQ_INTEGRITY);
	kfree(ctx);
}

static void bio_integrity_fs_case(struct kunit *test)
{
	struct bio_integrity_context *ctx;

	ctx = bio_integrity_context_alloc(REQ_OP_READ, 512);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	KUNIT_EXPECT_EQ(test, BI_ACT_BUFFER | BI_ACT_CHECK,
			fs_bio_integrity_alloc(&ctx->bio));
	KUNIT_ASSERT_NOT_NULL(test, ctx->bio.bi_integrity);
	fs_bio_integrity_free(&ctx->bio);
	KUNIT_EXPECT_NULL(test, ctx->bio.bi_integrity);

	ctx->queue.limits.integrity.flags = BLK_INTEGRITY_NOGENERATE;
	ctx->queue.limits.integrity.pi_tuple_size = 4;
	ctx->bio.bi_opf = REQ_OP_WRITE;
	ctx->bio.bi_iter.bi_size = 512;
	fs_bio_integrity_generate(&ctx->bio);
	KUNIT_ASSERT_NOT_NULL(test, ctx->bio.bi_integrity);
	fs_bio_integrity_free(&ctx->bio);
	KUNIT_EXPECT_EQ(test, 0, fs_bio_integrity_verify(&ctx->bio, 0, 512));
	kfree(ctx);
}

struct bio_integrity_worker {
	struct completion done;
	unsigned int errors;
};

static int bio_integrity_worker_thread(void *data)
{
	struct bio_integrity_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < BIO_INTEGRITY_ITERATIONS; iteration++) {
		struct bio_integrity_context *ctx;

		ctx = bio_integrity_context_alloc(REQ_OP_WRITE, 512);
		if (!ctx) {
			worker->errors++;
			break;
		}
		bio_integrity_init(&ctx->bio, &ctx->bip, ctx->bvecs, 4);
		bio_integrity_setup_default(&ctx->bio);
		bio_integrity_trim(&ctx->bio);
		if (ctx->bip.bip_iter.bi_size != 8 ||
		    bio_integrity_action(&ctx->bio) != 0)
			worker->errors++;
		kfree(ctx);
	}
	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void bio_integrity_concurrent_case(struct kunit *test)
{
	struct bio_integrity_worker workers[BIO_INTEGRITY_WORKERS] = {};
	struct task_struct *tasks[BIO_INTEGRITY_WORKERS] = {};
	bool timed_out = false;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(bio_integrity_worker_thread,
					   &workers[index], "bio-integrity-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 BIO_INTEGRITY_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, workers[index].errors);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_BIO_INTEGRITY_STATE
static void bio_integrity_native_failures(struct kunit *test)
{
	struct bio_integrity_context *ctx;
	int ret;

	ctx = bio_integrity_context_alloc(REQ_OP_WRITE, 512);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	rust_bio_integrity_test_reset();
	rust_bio_integrity_test_fail_next(RUST_BIO_INTEGRITY_TEST_ACTION);
	KUNIT_EXPECT_EQ(test, 0, bio_integrity_action(&ctx->bio));
	KUNIT_EXPECT_EQ(test, 1U, rust_bio_integrity_test_failure_count());
	rust_bio_integrity_test_fail_next(RUST_BIO_INTEGRITY_TEST_MAP_ITER);
	KUNIT_EXPECT_EQ(test, -ENOMEM, bio_integrity_map_iter(&ctx->bio, NULL));
	KUNIT_EXPECT_EQ(test, 2U, rust_bio_integrity_test_failure_count());
	ret = rust_bio_integrity_test_simulate_failure(99);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	kfree(ctx);
}

static void bio_integrity_stage_counts(struct kunit *test)
{
	struct bio_integrity_context *ctx;
	u32 count;

	ctx = bio_integrity_context_alloc(REQ_OP_READ, 512);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	rust_bio_integrity_test_reset();
	KUNIT_EXPECT_EQ(test, BI_ACT_BUFFER | BI_ACT_CHECK,
			bio_integrity_action(&ctx->bio));
	count = rust_bio_integrity_test_count(RUST_BIO_INTEGRITY_TEST_ACTION);
	KUNIT_EXPECT_EQ(test, 1U, count);
	count = rust_bio_integrity_test_count(RUST_BIO_INTEGRITY_TEST_ALLOC);
	KUNIT_EXPECT_EQ(test, 0U, count);
	kfree(ctx);
}
#endif

static struct kunit_case bio_integrity_test_cases[] = {
	KUNIT_CASE(bio_integrity_action_case),
	KUNIT_CASE(bio_integrity_payload_case),
	KUNIT_CASE(bio_integrity_default_case),
	KUNIT_CASE(bio_integrity_map_iter_case),
	KUNIT_CASE(bio_integrity_clone_case),
	KUNIT_CASE(bio_integrity_auto_case),
	KUNIT_CASE(bio_integrity_fs_case),
	KUNIT_CASE(bio_integrity_concurrent_case),
#ifdef CONFIG_RUST_BIO_INTEGRITY_STATE
	KUNIT_CASE(bio_integrity_native_failures),
	KUNIT_CASE(bio_integrity_stage_counts),
#endif
	{}
};

static struct kunit_suite bio_integrity_test_suite = {
	.name = "bio_integrity_state",
	.test_cases = bio_integrity_test_cases,
};

kunit_test_suite(bio_integrity_test_suite);

MODULE_DESCRIPTION("KUnit tests for BIO integrity state");
MODULE_LICENSE("GPL");
