// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/bio-vector-state-rust.h>
#include <linux/bio.h>
#include <linux/highmem.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/uio.h>
#include <linux/vmalloc.h>

#define BIO_VECTOR_WORKERS 4
#define BIO_VECTOR_ITERATIONS 64
#define BIO_VECTOR_TIMEOUT (5 * HZ)

static void bio_vector_page_and_folio(struct kunit *test)
{
	struct bio *bio = bio_alloc(NULL, 4, REQ_OP_WRITE, GFP_KERNEL);
	struct page *page = alloc_page(GFP_KERNEL);
	struct folio *folio = folio_alloc(GFP_KERNEL, 0);

	KUNIT_ASSERT_NOT_NULL(test, bio);
	KUNIT_ASSERT_NOT_NULL(test, page);
	KUNIT_ASSERT_NOT_NULL(test, folio);

	KUNIT_EXPECT_EQ(test, 512, bio_add_page(bio, page, 512, 0));
	KUNIT_EXPECT_TRUE(test, bio_add_folio(bio, folio, 1024, 0));
	KUNIT_EXPECT_EQ(test, 1536U, bio->bi_iter.bi_size);
	KUNIT_EXPECT_GE(test, bio->bi_vcnt, 1U);

	bio_uninit(bio);
	bio_put(bio);
	__free_page(page);
	folio_put(folio);
}

static void bio_vector_virt_and_vmalloc(struct kunit *test)
{
	struct bio *virt_bio = bio_alloc(NULL, 1, REQ_OP_WRITE, GFP_KERNEL);
	struct bio *vmalloc_bio = bio_alloc(NULL, 4, REQ_OP_WRITE, GFP_KERNEL);
	struct page *page = alloc_page(GFP_KERNEL);
	void *vaddr;

	KUNIT_ASSERT_NOT_NULL(test, virt_bio);
	KUNIT_ASSERT_NOT_NULL(test, vmalloc_bio);
	KUNIT_ASSERT_NOT_NULL(test, page);
	vaddr = vmalloc(2 * PAGE_SIZE);
	KUNIT_ASSERT_NOT_NULL(test, vaddr);

	bio_add_virt_nofail(virt_bio, page_address(page) + 64, 128);
	KUNIT_EXPECT_EQ(test, 128U, virt_bio->bi_iter.bi_size);
	KUNIT_EXPECT_EQ(test, 1U, virt_bio->bi_vcnt);

	KUNIT_EXPECT_TRUE(test,
			  bio_add_vmalloc(vmalloc_bio, vaddr, 2 * PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, 2 * PAGE_SIZE, vmalloc_bio->bi_iter.bi_size);
	KUNIT_EXPECT_GE(test, vmalloc_bio->bi_vcnt, 1U);

	bio_uninit(virt_bio);
	bio_put(virt_bio);
	bio_uninit(vmalloc_bio);
	bio_put(vmalloc_bio);
	__free_page(page);
	vfree(vaddr);
}

static void bio_vector_iov_bvec(struct kunit *test)
{
	struct page *page = alloc_page(GFP_KERNEL);
	struct bio_vec bvec;
	struct iov_iter iter;
	struct bio *set_bio;
	struct bio *get_bio;

	KUNIT_ASSERT_NOT_NULL(test, page);
	bvec = (struct bio_vec){
		.bv_page = page,
		.bv_len = 1024,
		.bv_offset = 0,
	};
	iov_iter_bvec(&iter, ITER_DEST, &bvec, 1, bvec.bv_len);

	set_bio = bio_alloc(NULL, 0, REQ_OP_READ, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, set_bio);
	KUNIT_EXPECT_TRUE(test, bio_iov_iter_set(set_bio, &iter));
	KUNIT_EXPECT_TRUE(test, bio_flagged(set_bio, BIO_CLONED));
	KUNIT_EXPECT_PTR_EQ(test, &bvec, set_bio->bi_io_vec);
	KUNIT_EXPECT_EQ(test, 1024U, set_bio->bi_iter.bi_size);
	bio_uninit(set_bio);
	bio_put(set_bio);

	iov_iter_bvec(&iter, ITER_DEST, &bvec, 1, bvec.bv_len);
	get_bio = bio_alloc(NULL, 0, REQ_OP_READ, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, get_bio);
	KUNIT_EXPECT_EQ(test, 0, bio_iov_iter_get_pages(get_bio, &iter, 0, 0));
	KUNIT_EXPECT_EQ(test, 1024U, get_bio->bi_iter.bi_size);
	KUNIT_EXPECT_EQ(test, 0U, iov_iter_count(&iter));
	bio_uninit(get_bio);
	bio_put(get_bio);
	__free_page(page);
}

static void bio_vector_copy_advance_free(struct kunit *test)
{
	struct bio *src = bio_alloc(NULL, 1, REQ_OP_WRITE, GFP_KERNEL);
	struct bio *dst = bio_alloc(NULL, 1, REQ_OP_WRITE, GFP_KERNEL);
	struct page *src_page = alloc_page(GFP_KERNEL);
	struct page *dst_page = alloc_page(GFP_KERNEL);
	void *src_buf;
	void *dst_buf;

	KUNIT_ASSERT_NOT_NULL(test, src);
	KUNIT_ASSERT_NOT_NULL(test, dst);
	KUNIT_ASSERT_NOT_NULL(test, src_page);
	KUNIT_ASSERT_NOT_NULL(test, dst_page);
	KUNIT_ASSERT_EQ(test, 512, bio_add_page(src, src_page, 512, 0));
	KUNIT_ASSERT_EQ(test, 512, bio_add_page(dst, dst_page, 512, 0));

	src_buf = kmap_local_page(src_page);
	dst_buf = kmap_local_page(dst_page);
	memset(src_buf, 0x5a, 512);
	memset(dst_buf, 0, 512);
	kunmap_local(dst_buf);
	kunmap_local(src_buf);

	bio_copy_data(dst, src);
	src_buf = kmap_local_page(src_page);
	dst_buf = kmap_local_page(dst_page);
	KUNIT_EXPECT_MEMEQ(test, src_buf, dst_buf, 512);
	kunmap_local(dst_buf);
	kunmap_local(src_buf);

	__bio_advance(src, 128);
	KUNIT_EXPECT_EQ(test, 384U, src->bi_iter.bi_size);
	bio_free_pages(src);
	bio_free_pages(dst);
	bio_uninit(src);
	bio_uninit(dst);
	bio_put(src);
	bio_put(dst);
}

static void bio_vector_dirty(struct kunit *test)
{
	struct bio *bio = bio_alloc(NULL, 1, REQ_OP_WRITE, GFP_KERNEL);
	struct page *page = alloc_page(GFP_KERNEL);
	struct folio *folio;

	KUNIT_ASSERT_NOT_NULL(test, bio);
	KUNIT_ASSERT_NOT_NULL(test, page);
	folio = page_folio(page);
	KUNIT_ASSERT_EQ(test, 512, bio_add_page(bio, page, 512, 0));
	bio_set_pages_dirty(bio);
	KUNIT_EXPECT_TRUE(test, folio_test_dirty(folio));

	bio_check_pages_dirty(bio);
	__free_page(page);
}

struct bio_vector_worker {
	struct completion done;
	unsigned int errors;
};

static int bio_vector_worker(void *data)
{
	struct bio_vector_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < BIO_VECTOR_ITERATIONS; iteration++) {
		struct bio *bio = bio_alloc(NULL, 1, REQ_OP_WRITE, GFP_KERNEL);
		struct page *page = alloc_page(GFP_KERNEL);

		if (!bio || !page) {
			worker->errors++;
			if (bio)
				bio_put(bio);
			if (page)
				__free_page(page);
			break;
		}
		if (bio_add_page(bio, page, 512, 0) != 512)
			worker->errors++;
		bio_free_pages(bio);
		bio_uninit(bio);
		bio_put(bio);
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void bio_vector_concurrent(struct kunit *test)
{
	struct bio_vector_worker workers[BIO_VECTOR_WORKERS] = {};
	struct task_struct *tasks[BIO_VECTOR_WORKERS] = {};
	bool timed_out = false;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(bio_vector_worker, &workers[index],
					   "bio-vector-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 BIO_VECTOR_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, workers[index].errors);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_BIO_VECTOR_STATE
static void bio_vector_native_failures(struct kunit *test)
{
	struct bio *bio = bio_alloc(NULL, 1, REQ_OP_WRITE, GFP_KERNEL);
	struct page *page = alloc_page(GFP_KERNEL);
	u32 stage;
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, bio);
	KUNIT_ASSERT_NOT_NULL(test, page);
	rust_bio_vector_test_reset();
	KUNIT_EXPECT_EQ(test, 0, bio_add_page(bio, page, 0, 0));
	rust_bio_vector_test_fail_next(RUST_BIO_VECTOR_TEST_ADD_APPEND);
	KUNIT_EXPECT_EQ(test, 0, bio_add_page(bio, page, 512, 0));
	KUNIT_EXPECT_EQ(test, 1U, rust_bio_vector_test_failure_count());
	rust_bio_vector_test_fail_next(RUST_BIO_VECTOR_TEST_ADD_MERGE);
	stage = RUST_BIO_VECTOR_TEST_ADD_MERGE;
	ret = rust_bio_vector_test_simulate_failure(stage);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 2U, rust_bio_vector_test_failure_count());
	ret = rust_bio_vector_test_simulate_failure(99);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);

	bio_uninit(bio);
	bio_put(bio);
	__free_page(page);
}

static void bio_vector_stage_counts(struct kunit *test)
{
	struct bio *bio = bio_alloc(NULL, 2, REQ_OP_WRITE, GFP_KERNEL);
	struct page *page = alloc_page(GFP_KERNEL);
	u32 count;

	KUNIT_ASSERT_NOT_NULL(test, bio);
	KUNIT_ASSERT_NOT_NULL(test, page);
	rust_bio_vector_test_reset();
	KUNIT_EXPECT_EQ(test, 512, bio_add_page(bio, page, 512, 0));
	count = rust_bio_vector_test_count(RUST_BIO_VECTOR_TEST_ADD_ENTRY);
	KUNIT_EXPECT_EQ(test, 1U, count);
	count = rust_bio_vector_test_count(RUST_BIO_VECTOR_TEST_ADD_APPEND);
	KUNIT_EXPECT_EQ(test, 1U, count);
	count = rust_bio_vector_test_count(RUST_BIO_VECTOR_TEST_COPY);
	KUNIT_EXPECT_EQ(test, 0U, count);

	bio_free_pages(bio);
	bio_uninit(bio);
	bio_put(bio);
}
#endif

static struct kunit_case bio_vector_test_cases[] = {
	KUNIT_CASE(bio_vector_page_and_folio),
	KUNIT_CASE(bio_vector_virt_and_vmalloc),
	KUNIT_CASE(bio_vector_iov_bvec),
	KUNIT_CASE(bio_vector_copy_advance_free),
	KUNIT_CASE(bio_vector_dirty),
	KUNIT_CASE(bio_vector_concurrent),
#ifdef CONFIG_RUST_BIO_VECTOR_STATE
	KUNIT_CASE(bio_vector_native_failures),
	KUNIT_CASE(bio_vector_stage_counts),
#endif
	{}
};

static struct kunit_suite bio_vector_test_suite = {
	.name = "bio_vector_state",
	.test_cases = bio_vector_test_cases,
};

kunit_test_suite(bio_vector_test_suite);
