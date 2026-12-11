// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/bio-split-state-rust.h>
#include <linux/bio.h>
#include <linux/blkdev.h>
#include <linux/completion.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/limits.h>
#include <linux/major.h>
#include <linux/mm.h>

#define BIO_SPLIT_WORKERS 4
#define BIO_SPLIT_ITERATIONS 64
#define BIO_SPLIT_TIMEOUT (5 * HZ)

static void bio_split_limits_init(struct queue_limits *lim)
{
	memset(lim, 0, sizeof(*lim));
	lim->logical_block_size = 512;
	lim->physical_block_size = 512;
	lim->max_segments = 4;
	lim->max_segment_size = PAGE_SIZE;
	lim->seg_boundary_mask = ULONG_MAX;
	lim->max_fast_segment_size = UINT_MAX;
	lim->max_sectors = 1024;
	lim->max_discard_sectors = 1024;
	lim->max_write_zeroes_sectors = 1024;
	lim->max_zone_append_sectors = 1024;
	lim->discard_granularity = 512;
}

static void bio_split_fit(struct kunit *test)
{
	struct queue_limits lim;
	struct bio *bio = bio_alloc(NULL, 2, REQ_OP_WRITE, GFP_KERNEL);
	struct page *page = alloc_page(GFP_KERNEL);
	unsigned int segs = 0;

	KUNIT_ASSERT_NOT_NULL(test, bio);
	KUNIT_ASSERT_NOT_NULL(test, page);
	bio_split_limits_init(&lim);
	KUNIT_ASSERT_EQ(test, 512, bio_add_page(bio, page, 512, 0));

	KUNIT_EXPECT_EQ(test, 0, bio_split_io_at(bio, &lim, &segs, 1024, 0));
	KUNIT_EXPECT_EQ(test, 1U, segs);
	KUNIT_EXPECT_EQ(test, 0U, bio->bi_bvec_gap_bit);

	bio_uninit(bio);
	bio_put(bio);
	__free_page(page);
}

static void bio_split_segment_limit(struct kunit *test)
{
	struct queue_limits lim;
	struct bio *bio =
		bio_alloc(NULL, 2, REQ_OP_WRITE | REQ_POLLED, GFP_KERNEL);
	struct page *first = alloc_page(GFP_KERNEL);
	struct page *second = alloc_page(GFP_KERNEL);
	unsigned int segs = 0;

	KUNIT_ASSERT_NOT_NULL(test, bio);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);
	bio_split_limits_init(&lim);
	lim.max_segments = 1;
	KUNIT_ASSERT_EQ(test, 512, bio_add_page(bio, first, 512, 0));
	KUNIT_ASSERT_EQ(test, 512, bio_add_page(bio, second, 512, 0));

	KUNIT_EXPECT_EQ(test, 1, bio_split_io_at(bio, &lim, &segs, 1024, 0));
	KUNIT_EXPECT_EQ(test, 1U, segs);
	KUNIT_EXPECT_EQ(test, 0U, bio->bi_opf & REQ_POLLED);

	bio_uninit(bio);
	bio_put(bio);
	__free_page(first);
	__free_page(second);
}

static void bio_split_alignment(struct kunit *test)
{
	struct queue_limits lim;
	struct bio *bio = bio_alloc(NULL, 1, REQ_OP_WRITE, GFP_KERNEL);
	struct page *page = alloc_page(GFP_KERNEL);
	unsigned int segs = 0;

	KUNIT_ASSERT_NOT_NULL(test, bio);
	KUNIT_ASSERT_NOT_NULL(test, page);
	bio_split_limits_init(&lim);
	lim.dma_alignment = 511;
	KUNIT_ASSERT_EQ(test, 512, bio_add_page(bio, page, 512, 64));

	KUNIT_EXPECT_EQ(test, -EINVAL,
			bio_split_io_at(bio, &lim, &segs, 1024, 0));

	bio_uninit(bio);
	bio_put(bio);
	__free_page(page);
}

static void bio_split_restrictions(struct kunit *test)
{
	struct queue_limits lim;
	struct bio *wait = bio_alloc(NULL, 2, REQ_OP_WRITE, GFP_KERNEL);
	struct bio *atomic = bio_alloc(NULL, 2, REQ_OP_WRITE, GFP_KERNEL);
	struct page *wait_pages[2];
	struct page *atomic_pages[2];
	unsigned int segs;
	int index;

	KUNIT_ASSERT_NOT_NULL(test, wait);
	KUNIT_ASSERT_NOT_NULL(test, atomic);
	bio_split_limits_init(&lim);
	lim.max_segments = 1;

	for (index = 0; index < 2; index++) {
		wait_pages[index] = alloc_page(GFP_KERNEL);
		atomic_pages[index] = alloc_page(GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, wait_pages[index]);
		KUNIT_ASSERT_NOT_NULL(test, atomic_pages[index]);
		KUNIT_ASSERT_EQ(test, 512,
				bio_add_page(wait, wait_pages[index], 512, 0));
		KUNIT_ASSERT_EQ(test, 512,
				bio_add_page(atomic, atomic_pages[index], 512,
					     0));
	}
	wait->bi_opf |= REQ_NOWAIT;
	atomic->bi_opf |= REQ_ATOMIC;

	KUNIT_EXPECT_EQ(test, -EAGAIN,
			bio_split_io_at(wait, &lim, &segs, 1024, 0));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			bio_split_io_at(atomic, &lim, &segs, 1024, 0));

	bio_uninit(wait);
	bio_put(wait);
	bio_uninit(atomic);
	bio_put(atomic);
	for (index = 0; index < 2; index++) {
		__free_page(wait_pages[index]);
		__free_page(atomic_pages[index]);
	}
}

static void bio_split_special_ops(struct kunit *test)
{
	struct queue_limits lim;
	struct bio *discard = bio_alloc(NULL, 1, REQ_OP_DISCARD, GFP_KERNEL);
	struct bio *zeroes =
		bio_alloc(NULL, 1, REQ_OP_WRITE_ZEROES, GFP_KERNEL);
	struct bio *zone = bio_alloc(NULL, 1, REQ_OP_ZONE_APPEND, GFP_KERNEL);
	struct page *discard_page = alloc_page(GFP_KERNEL);
	struct page *zeroes_page = alloc_page(GFP_KERNEL);
	struct page *zone_page = alloc_page(GFP_KERNEL);
	unsigned int segs;

	KUNIT_ASSERT_NOT_NULL(test, discard);
	KUNIT_ASSERT_NOT_NULL(test, zeroes);
	KUNIT_ASSERT_NOT_NULL(test, zone);
	KUNIT_ASSERT_NOT_NULL(test, discard_page);
	KUNIT_ASSERT_NOT_NULL(test, zeroes_page);
	KUNIT_ASSERT_NOT_NULL(test, zone_page);
	bio_split_limits_init(&lim);
	KUNIT_ASSERT_EQ(test, 512, bio_add_page(discard, discard_page, 512, 0));
	KUNIT_ASSERT_EQ(test, 512, bio_add_page(zeroes, zeroes_page, 512, 0));
	KUNIT_ASSERT_EQ(test, 512, bio_add_page(zone, zone_page, 512, 0));

	KUNIT_EXPECT_PTR_EQ(test, discard,
			    bio_split_discard(discard, &lim, &segs));
	KUNIT_EXPECT_EQ(test, 1U, segs);
	KUNIT_EXPECT_PTR_EQ(test, zeroes,
			    bio_split_write_zeroes(zeroes, &lim, &segs));
	KUNIT_EXPECT_EQ(test, 0U, segs);
	KUNIT_EXPECT_PTR_EQ(test, zone,
			    bio_split_zone_append(zone, &lim, &segs));
	KUNIT_EXPECT_EQ(test, 1U, segs);

	bio_uninit(discard);
	bio_put(discard);
	bio_uninit(zeroes);
	bio_put(zeroes);
	bio_uninit(zone);
	bio_put(zone);
	__free_page(discard_page);
	__free_page(zeroes_page);
	__free_page(zone_page);
}

static void bio_split_dispatch(struct kunit *test)
{
	struct queue_limits lim;
	struct bio *bio = bio_alloc(NULL, 1, REQ_OP_FLUSH, GFP_KERNEL);
	unsigned int segs = 1;

	KUNIT_ASSERT_NOT_NULL(test, bio);
	bio_split_limits_init(&lim);

	KUNIT_EXPECT_PTR_EQ(test, bio, __bio_split_to_limits(bio, &lim, &segs));
	KUNIT_EXPECT_EQ(test, 0U, segs);

	bio_uninit(bio);
	bio_put(bio);
}

static void bio_split_parent_endio(struct bio *bio)
{
	struct completion *done = bio->bi_private;

	complete(done);
	bio_put(bio);
}

static void bio_split_submit_chain(struct kunit *test)
{
	struct completion done;
	struct file *file;
	struct block_device *bdev;
	struct bio *bio;
	struct bio *split;
	struct page *page;

	file = bdev_file_open_by_dev(MKDEV(LOOP_MAJOR, 0), BLK_OPEN_READ, NULL,
				     NULL);
	if (IS_ERR(file))
		kunit_skip(test, "loop0 is not available after device init");
	bdev = file_bdev(file);
	bio = bio_alloc(bdev, 1, REQ_OP_READ | REQ_SYNC, GFP_KERNEL);
	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, bio);
	KUNIT_ASSERT_NOT_NULL(test, page);
	KUNIT_ASSERT_EQ(test, 1024, bio_add_page(bio, page, 1024, 0));
	init_completion(&done);
	bio->bi_private = &done;
	bio->bi_end_io = bio_split_parent_endio;

	split = bio_submit_split_bioset(bio, 1, &bdev->bd_disk->bio_split);
	KUNIT_ASSERT_NOT_NULL(test, split);
	KUNIT_EXPECT_EQ(test, 512U, split->bi_iter.bi_size);
	submit_bio_noacct(split);
	KUNIT_EXPECT_TRUE(test, wait_for_completion_timeout(&done,
							    BIO_SPLIT_TIMEOUT));

	__free_page(page);
	fput(file);
}

static void bio_split_device_limits(struct kunit *test)
{
	struct file *file;
	struct block_device *bdev;
	struct bio *bio;
	struct page *page;

	file = bdev_file_open_by_dev(MKDEV(LOOP_MAJOR, 0), BLK_OPEN_READ, NULL,
				     NULL);
	if (IS_ERR(file))
		kunit_skip(test, "loop0 is not available after device init");
	bdev = file_bdev(file);
	bio = bio_alloc(bdev, 1, REQ_OP_READ, GFP_KERNEL);
	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, bio);
	KUNIT_ASSERT_NOT_NULL(test, page);
	KUNIT_ASSERT_EQ(test, 512, bio_add_page(bio, page, 512, 0));

	KUNIT_EXPECT_PTR_EQ(test, bio, bio_split_to_limits(bio));
	bio_uninit(bio);
	bio_put(bio);
	__free_page(page);
	fput(file);
}

struct bio_split_worker {
	struct completion done;
	unsigned int errors;
};

static int bio_split_worker_thread(void *data)
{
	struct bio_split_worker *worker = data;
	struct queue_limits lim;
	unsigned int iteration;

	bio_split_limits_init(&lim);
	for (iteration = 0; iteration < BIO_SPLIT_ITERATIONS; iteration++) {
		struct bio *bio = bio_alloc(NULL, 1, REQ_OP_WRITE, GFP_KERNEL);
		struct page *page = alloc_page(GFP_KERNEL);
		unsigned int segs = 0;

		if (!bio || !page) {
			worker->errors++;
			if (bio)
				bio_put(bio);
			if (page)
				__free_page(page);
			break;
		}
		if (bio_add_page(bio, page, 512, 0) != 512 ||
		    bio_split_io_at(bio, &lim, &segs, 1024, 0) != 0 ||
		    segs != 1)
			worker->errors++;
		bio_uninit(bio);
		bio_put(bio);
		__free_page(page);
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void bio_split_concurrent(struct kunit *test)
{
	struct bio_split_worker workers[BIO_SPLIT_WORKERS] = {};
	struct task_struct *tasks[BIO_SPLIT_WORKERS] = {};
	bool timed_out = false;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(bio_split_worker_thread,
					   &workers[index], "bio-split-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 BIO_SPLIT_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, workers[index].errors);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_BIO_SPLIT_STATE
static void bio_split_native_failures(struct kunit *test)
{
	struct queue_limits lim;
	struct bio *bio = bio_alloc(NULL, 1, REQ_OP_WRITE, GFP_KERNEL);
	struct page *page = alloc_page(GFP_KERNEL);
	unsigned int stage;
	unsigned int segs;
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, bio);
	KUNIT_ASSERT_NOT_NULL(test, page);
	bio_split_limits_init(&lim);
	KUNIT_ASSERT_EQ(test, 512, bio_add_page(bio, page, 512, 0));

	rust_bio_split_test_reset();
	rust_bio_split_test_fail_next(RUST_BIO_SPLIT_TEST_IO_ENTRY);
	ret = bio_split_io_at(bio, &lim, &segs, 1024, 0);
	KUNIT_EXPECT_EQ(test, -EAGAIN, ret);
	KUNIT_EXPECT_EQ(test, 1U, rust_bio_split_test_failure_count());
	rust_bio_split_test_fail_next(RUST_BIO_SPLIT_TEST_IO_ALIGN_DOWN);
	stage = RUST_BIO_SPLIT_TEST_IO_ALIGN_DOWN;
	ret = rust_bio_split_test_simulate_failure(stage);
	KUNIT_EXPECT_EQ(test, -EAGAIN, ret);
	KUNIT_EXPECT_EQ(test, 2U, rust_bio_split_test_failure_count());
	ret = rust_bio_split_test_simulate_failure(99);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);

	bio_uninit(bio);
	bio_put(bio);
	__free_page(page);
}

static void bio_split_stage_counts(struct kunit *test)
{
	struct queue_limits lim;
	struct bio *bio = bio_alloc(NULL, 1, REQ_OP_WRITE, GFP_KERNEL);
	struct page *page = alloc_page(GFP_KERNEL);
	u32 count;
	unsigned int segs;

	KUNIT_ASSERT_NOT_NULL(test, bio);
	KUNIT_ASSERT_NOT_NULL(test, page);
	bio_split_limits_init(&lim);
	KUNIT_ASSERT_EQ(test, 512, bio_add_page(bio, page, 512, 0));
	rust_bio_split_test_reset();
	KUNIT_EXPECT_EQ(test, 0, bio_split_io_at(bio, &lim, &segs, 1024, 0));
	count = rust_bio_split_test_count(RUST_BIO_SPLIT_TEST_IO_ENTRY);
	KUNIT_EXPECT_EQ(test, 1U, count);
	count = rust_bio_split_test_count(RUST_BIO_SPLIT_TEST_IO_ITER);
	KUNIT_EXPECT_EQ(test, 1U, count);
	count = rust_bio_split_test_count(RUST_BIO_SPLIT_TEST_IO_PUBLISH);
	KUNIT_EXPECT_EQ(test, 1U, count);

	bio_uninit(bio);
	bio_put(bio);
	__free_page(page);
}
#endif

static struct kunit_case bio_split_test_cases[] = {
	KUNIT_CASE(bio_split_fit),
	KUNIT_CASE(bio_split_segment_limit),
	KUNIT_CASE(bio_split_alignment),
	KUNIT_CASE(bio_split_restrictions),
	KUNIT_CASE(bio_split_special_ops),
	KUNIT_CASE(bio_split_dispatch),
	KUNIT_CASE(bio_split_submit_chain),
	KUNIT_CASE(bio_split_device_limits),
	KUNIT_CASE(bio_split_concurrent),
#ifdef CONFIG_RUST_BIO_SPLIT_STATE
	KUNIT_CASE(bio_split_native_failures),
	KUNIT_CASE(bio_split_stage_counts),
#endif
	{}
};

static struct kunit_suite bio_split_test_suite = {
	.name = "bio_split_state",
	.test_cases = bio_split_test_cases,
};

kunit_test_suite(bio_split_test_suite);

MODULE_DESCRIPTION("KUnit tests for BIO split state");
MODULE_LICENSE("GPL");
