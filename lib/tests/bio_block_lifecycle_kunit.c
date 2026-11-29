// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/bio-block-lifecycle-rust.h>
#include <linux/bio.h>
#include <linux/blkdev.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/major.h>
#include <linux/sched.h>
#include <linux/slab.h>

#define BIO_TEST_WORKERS	4
#define BIO_TEST_ITERATIONS	64
#define BIO_TEST_TIMEOUT	(5 * HZ)
#define BIO_TEST_INLINE_VECS	4

struct bio_test_worker {
	struct completion done;
	struct bio_set *bs;
	unsigned int errors;
};

static struct bio *bio_test_alloc(unsigned short nr_vecs)
{
	return bio_alloc(NULL, nr_vecs, REQ_OP_WRITE, GFP_KERNEL);
}

static void bio_test_parent_endio(struct bio *bio)
{
	struct completion *done = bio->bi_private;

	complete(done);
	bio_put(bio);
}

static void bio_test_manual_submit(struct bio *bio, void *priv)
{
	int *submitted = priv;

	*submitted = 1;
	bio->bi_status = BLK_STS_OK;
	bio_endio(bio);
}

#ifdef CONFIG_RUST_BIO_BLOCK_LIFECYCLE
static void bio_test_capture_endio(struct bio *bio)
{
	int *status = bio->bi_private;

	*status = bio->bi_status;
	bio_put(bio);
}
#endif

static void bio_test_alloc_sizes(struct kunit *test)
{
	struct bio *small = bio_test_alloc(BIO_TEST_INLINE_VECS);
	struct bio *medium = bio_test_alloc(100);
	struct bio *large = bio_test_alloc(BIO_MAX_VECS);
	struct bio *zero = bio_test_alloc(0);

	KUNIT_ASSERT_NOT_NULL(test, small);
	KUNIT_ASSERT_NOT_NULL(test, medium);
	KUNIT_ASSERT_NOT_NULL(test, large);
	KUNIT_ASSERT_NOT_NULL(test, zero);
	KUNIT_EXPECT_EQ(test, (unsigned short)BIO_TEST_INLINE_VECS,
			small->bi_max_vecs);
	KUNIT_EXPECT_EQ(test, (unsigned short)128, medium->bi_max_vecs);
	KUNIT_EXPECT_EQ(test, (unsigned short)BIO_MAX_VECS,
			large->bi_max_vecs);
	KUNIT_EXPECT_EQ(test, (unsigned short)0, zero->bi_max_vecs);

	bio_put(small);
	bio_put(medium);
	bio_put(large);
	bio_put(zero);
}

static void bio_test_init_reset(struct kunit *test)
{
	struct bio *bio = bio_kmalloc(BIO_TEST_INLINE_VECS, GFP_KERNEL);

	KUNIT_ASSERT_NOT_NULL(test, bio);
	bio_init(bio, NULL, bio_inline_vecs(bio), BIO_TEST_INLINE_VECS,
		 REQ_OP_WRITE);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&bio->__bi_remaining));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&bio->__bi_cnt));
	KUNIT_EXPECT_EQ(test, (unsigned short)BIO_TEST_INLINE_VECS,
			bio->bi_max_vecs);

	bio->bi_io_vec[0].bv_len = 512;
	bio->bi_vcnt = 1;
	bio->bi_iter.bi_size = 512;
	bio->bi_end_io = bio_test_parent_endio;
	bio->bi_private = bio;
	bio_reset(bio, NULL, REQ_OP_READ);
	KUNIT_EXPECT_EQ(test, 0U, bio->bi_iter.bi_size);
	KUNIT_EXPECT_EQ(test, 0U, bio->bi_vcnt);
	KUNIT_EXPECT_NULL(test, bio->bi_end_io);
	KUNIT_EXPECT_PTR_EQ(test, bio_inline_vecs(bio), bio->bi_io_vec);

	bio->bi_io_vec[0].bv_len = 512;
	bio->bi_vcnt = 1;
	bio->bi_iter.bi_size = 512;
	bio->bi_end_io = bio_test_parent_endio;
	bio->bi_private = bio;
	bio_reuse(bio, REQ_OP_READ);
	KUNIT_EXPECT_EQ(test, 512U, bio->bi_iter.bi_size);
	KUNIT_EXPECT_EQ(test, 1U, bio->bi_vcnt);
	KUNIT_EXPECT_TRUE(test, bio->bi_end_io == bio_test_parent_endio);
	KUNIT_EXPECT_PTR_EQ(test, bio, bio->bi_private);

	bio_uninit(bio);
	kfree(bio);

	KUNIT_EXPECT_NULL(test,
			  bio_kmalloc(BIO_MAX_INLINE_VECS + 1, GFP_KERNEL));
}

static void bio_test_clone(struct kunit *test)
{
	struct bio source_storage = {};
	struct bio *source = bio_test_alloc(BIO_TEST_INLINE_VECS);
	struct bio *clone;
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, source);
	source->bi_io_vec[0].bv_len = 1024;
	source->bi_vcnt = 1;
	source->bi_iter.bi_sector = 7;
	source->bi_iter.bi_size = 1024;

	clone = bio_alloc_clone(NULL, source, GFP_KERNEL, &fs_bio_set);
	KUNIT_ASSERT_NOT_NULL(test, clone);
	KUNIT_EXPECT_TRUE(test, bio_flagged(clone, BIO_CLONED));
	KUNIT_EXPECT_PTR_EQ(test, source->bi_io_vec, clone->bi_io_vec);
	KUNIT_EXPECT_EQ(test, source->bi_iter.bi_sector,
			clone->bi_iter.bi_sector);
	KUNIT_EXPECT_EQ(test, source->bi_iter.bi_size,
			clone->bi_iter.bi_size);
	bio_put(clone);

	ret = bio_init_clone(NULL, &source_storage, source, GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, bio_flagged(&source_storage, BIO_CLONED));
	KUNIT_EXPECT_PTR_EQ(test, source->bi_io_vec,
			    source_storage.bi_io_vec);
	bio_uninit(&source_storage);
	bio_put(source);
}

static void bio_test_chain(struct kunit *test)
{
	struct completion done;
	struct bio *parent = bio_test_alloc(BIO_TEST_INLINE_VECS);
	struct bio *child = bio_test_alloc(BIO_TEST_INLINE_VECS);

	KUNIT_ASSERT_NOT_NULL(test, parent);
	KUNIT_ASSERT_NOT_NULL(test, child);
	init_completion(&done);
	parent->bi_private = &done;
	parent->bi_end_io = bio_test_parent_endio;
	bio_chain(child, parent);

	KUNIT_EXPECT_FALSE(test, completion_done(&done));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&parent->__bi_remaining));
	bio_endio(child);
	KUNIT_EXPECT_FALSE(test, completion_done(&done));
	bio_endio(parent);
	KUNIT_EXPECT_TRUE(test, completion_done(&done));
}

static void bio_test_await(struct kunit *test)
{
	struct bio *bio = bio_test_alloc(BIO_TEST_INLINE_VECS);
	int submitted = 0;

	KUNIT_ASSERT_NOT_NULL(test, bio);
	bio_await(bio, &submitted, bio_test_manual_submit);
	KUNIT_EXPECT_EQ(test, 1, submitted);
	KUNIT_EXPECT_EQ(test, BLK_STS_OK, bio->bi_status);
	bio_put(bio);
}

static void bio_test_split_trim(struct kunit *test)
{
	struct bio *source = bio_test_alloc(BIO_TEST_INLINE_VECS);
	struct bio *split;

	KUNIT_ASSERT_NOT_NULL(test, source);
	source->bi_io_vec[0].bv_len = 4096;
	source->bi_vcnt = 1;
	source->bi_iter.bi_size = 4096;

	split = bio_split(source, 4, GFP_KERNEL, &fs_bio_set);
	KUNIT_ASSERT_FALSE(test, IS_ERR(split));
	KUNIT_EXPECT_EQ(test, 2048U, source->bi_iter.bi_size);
	KUNIT_EXPECT_EQ(test, 2048U, split->bi_iter.bi_size);
	KUNIT_EXPECT_PTR_EQ(test, source->bi_io_vec, split->bi_io_vec);

	bio_trim(split, 1, 2);
	KUNIT_EXPECT_EQ(test, 1024U, split->bi_iter.bi_size);
	KUNIT_EXPECT_EQ(test, 1U, split->bi_iter.bi_sector);
	bio_put(split);
	bio_put(source);
}

static int bio_test_worker(void *data)
{
	struct bio_test_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < BIO_TEST_ITERATIONS; iteration++) {
		struct bio *bio = bio_alloc_bioset(NULL, BIO_TEST_INLINE_VECS,
						  REQ_OP_WRITE, GFP_KERNEL,
						  worker->bs);

		if (!bio) {
			worker->errors++;
			break;
		}
		bio->bi_iter.bi_size = 512;
		bio_put(bio);
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void bio_test_concurrent_cache(struct kunit *test)
{
	struct bio_set bs;
	struct bio_test_worker workers[BIO_TEST_WORKERS] = {};
	struct task_struct *tasks[BIO_TEST_WORKERS] = {};
	bool timed_out = false;
	unsigned int index;
	int ret;

	ret = bioset_init(&bs, 2, 0,
			  BIOSET_NEED_BVECS | BIOSET_PERCPU_CACHE);
	KUNIT_ASSERT_EQ(test, 0, ret);

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		workers[index].bs = &bs;
		tasks[index] = kthread_run(bio_test_worker, &workers[index],
					   "bio-kunit-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 BIO_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, workers[index].errors);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	bioset_exit(&bs);
}

static void bio_test_submit_loop(struct kunit *test)
{
	struct file *file;
	struct block_device *bdev;
	struct bio *bio;
	int ret;

	file = bdev_file_open_by_dev(MKDEV(LOOP_MAJOR, 0), BLK_OPEN_READ,
				     NULL, NULL);
	if (IS_ERR(file))
		kunit_skip(test, "loop0 is not available after device init");
	bdev = file_bdev(file);

	bio = bio_alloc(bdev, 0, REQ_OP_READ | REQ_SYNC, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, bio);
	ret = submit_bio_wait(bio);
	KUNIT_EXPECT_LE(test, ret, 0);
	bio_put(bio);
	fput(file);
}

#ifdef CONFIG_RUST_BIO_BLOCK_LIFECYCLE
static void bio_test_submit_failure(struct kunit *test)
{
	struct bio *bio = bio_test_alloc(0);
	int status = -1;

	KUNIT_ASSERT_NOT_NULL(test, bio);
	bio->bi_private = &status;
	bio->bi_end_io = bio_test_capture_endio;
	rust_bio_test_fail_next(RUST_BIO_TEST_FAIL_SUBMIT);
	submit_bio_noacct(bio);
	KUNIT_EXPECT_EQ(test, BLK_STS_IOERR, status);
	KUNIT_EXPECT_EQ(test, 1U, rust_bio_test_failure_count());
	rust_bio_test_reset();
}

static void bio_test_allocation_failures(struct kunit *test)
{
	struct bio_set bs;
	struct bio *bio;
	unsigned int failures;
	int ret;

	rust_bio_test_reset();
	ret = bioset_init(&bs, 2, 0, BIOSET_NEED_BVECS);
	KUNIT_ASSERT_EQ(test, 0, ret);

	rust_bio_test_fail_next(RUST_BIO_TEST_FAIL_SLAB);
	bio = bio_alloc_bioset(NULL, BIO_TEST_INLINE_VECS, REQ_OP_WRITE,
			       GFP_KERNEL, &bs);
	KUNIT_ASSERT_NOT_NULL(test, bio);
	KUNIT_EXPECT_EQ(test, 1U, rust_bio_test_failure_count());
	bio_put(bio);

	failures = rust_bio_test_failure_count();
	rust_bio_test_fail_next(RUST_BIO_TEST_FAIL_BVECS);
	KUNIT_EXPECT_NULL(test,
			  bio_alloc_bioset(NULL, 100, REQ_OP_WRITE,
					   GFP_KERNEL, &bs));
	KUNIT_EXPECT_EQ(test, failures + 1,
			rust_bio_test_failure_count());

	failures = rust_bio_test_failure_count();
	rust_bio_test_fail_next(RUST_BIO_TEST_FAIL_MEMPOOL);
	KUNIT_EXPECT_NULL(test,
			  bio_alloc_bioset(NULL, BIO_TEST_INLINE_VECS,
					   REQ_OP_WRITE, GFP_KERNEL, &bs));
	KUNIT_EXPECT_EQ(test, failures + 1,
			rust_bio_test_failure_count());

	bioset_exit(&bs);
	rust_bio_test_reset();
}
#endif

static struct kunit_case bio_block_lifecycle_test_cases[] = {
	KUNIT_CASE(bio_test_alloc_sizes),
	KUNIT_CASE(bio_test_init_reset),
	KUNIT_CASE(bio_test_clone),
	KUNIT_CASE(bio_test_chain),
	KUNIT_CASE(bio_test_await),
	KUNIT_CASE(bio_test_split_trim),
	KUNIT_CASE(bio_test_concurrent_cache),
	KUNIT_CASE(bio_test_submit_loop),
#ifdef CONFIG_RUST_BIO_BLOCK_LIFECYCLE
	KUNIT_CASE(bio_test_submit_failure),
	KUNIT_CASE(bio_test_allocation_failures),
#endif
	{}
};

static struct kunit_suite bio_block_lifecycle_test_suite = {
	.name = "bio_block_lifecycle",
	.test_cases = bio_block_lifecycle_test_cases,
};

kunit_test_suite(bio_block_lifecycle_test_suite);
