// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/file.h>
#include <linux/fs.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/page-flags.h>
#include <linux/pagemap.h>
#include <linux/sched.h>
#include <linux/shmem_fs.h>

#define FILEMAP_RA_TEST_MAX_PAGES 128
#define FILEMAP_RA_TEST_FILE_PAGES 256
#define FILEMAP_RA_TEST_SCAN_PAGES 512
#define FILEMAP_RA_TEST_WORKERS 4
#define FILEMAP_RA_TEST_ITERATIONS 8

struct filemap_ra_fixture {
	struct file *file;
	struct address_space *mapping;
	const struct address_space_operations *original_aops;
	void *original_i_private;
	loff_t original_size;
	atomic_t attempts;
	atomic_t pages_read;
	bool fail_readahead;
};

struct filemap_ra_worker {
	struct completion done;
	atomic_t errors;
	unsigned int id;
};

static void filemap_ra_test_readahead(struct readahead_control *ractl)
{
	struct filemap_ra_fixture *fixture = ractl->mapping->host->i_private;
	struct folio *folio;

	if (!fixture || fixture->mapping != ractl->mapping) {
		pr_err("filemap readahead test lost fixture\n");
		return;
	}

	atomic_inc(&fixture->attempts);
	if (fixture->fail_readahead)
		return;

	while ((folio = readahead_folio(ractl)) != NULL) {
		folio_mark_uptodate(folio);
		atomic_add(folio_nr_pages(folio), &fixture->pages_read);
		folio_unlock(folio);
	}
}

static const struct address_space_operations filemap_ra_test_aops = {
	.readahead = filemap_ra_test_readahead,
};

static void filemap_ra_fixture_destroy(void *data)
{
	struct filemap_ra_fixture *fixture = data;
	pgoff_t index = 0;

	if (!fixture->mapping)
		return;

	while (index < FILEMAP_RA_TEST_SCAN_PAGES) {
		struct folio *folio =
			filemap_get_folio(fixture->mapping, index);

		if (IS_ERR(folio)) {
			index++;
			continue;
		}
		index = folio_next_index(folio);
		if (folio_test_writeback(folio))
			folio_end_writeback(folio);
		if (folio_test_dirty(folio))
			__folio_cancel_dirty(folio);
		folio_lock(folio);
		filemap_remove_folio(folio);
		folio_put(folio);
	}

	if (fixture->original_aops)
		fixture->mapping->a_ops = fixture->original_aops;
	if (fixture->mapping->host) {
		fixture->mapping->host->i_private = fixture->original_i_private;
		i_size_write(fixture->mapping->host, fixture->original_size);
	}
	if (fixture->file)
		fput(fixture->file);
	fixture->mapping = NULL;
}

static int filemap_ra_fixture_init(struct filemap_ra_fixture *fixture)
{
	memset(fixture, 0, sizeof(*fixture));
	fixture->file = shmem_file_setup("[filemap-readahead]", PAGE_SIZE,
					 EMPTY_VMA_FLAGS);
	if (IS_ERR_OR_NULL(fixture->file)) {
		fixture->file = NULL;
		return -ENOMEM;
	}

	fixture->mapping = fixture->file->f_mapping;
	fixture->original_aops = fixture->mapping->a_ops;
	fixture->original_i_private = fixture->mapping->host->i_private;
	fixture->original_size = i_size_read(fixture->mapping->host);
	fixture->mapping->host->i_private = fixture;
	fixture->mapping->a_ops = &filemap_ra_test_aops;
	i_size_write(fixture->mapping->host,
		     (loff_t)FILEMAP_RA_TEST_FILE_PAGES * PAGE_SIZE);
	atomic_set(&fixture->attempts, 0);
	atomic_set(&fixture->pages_read, 0);
	return 0;
}

static struct filemap_ra_fixture *filemap_ra_fixture_create(struct kunit *test)
{
	struct filemap_ra_fixture *fixture;
	int ret;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, filemap_ra_fixture_destroy,
					 fixture));
	ret = filemap_ra_fixture_init(fixture);
	KUNIT_ASSERT_EQ(test, 0, ret);
	return fixture;
}

static void filemap_ra_reset_state(struct filemap_ra_fixture *fixture)
{
	memset(&fixture->file->f_ra, 0, sizeof(fixture->file->f_ra));
	fixture->file->f_ra.ra_pages = FILEMAP_RA_TEST_MAX_PAGES;
	fixture->file->f_ra.prev_pos = -1;
}

static void filemap_ra_insert_page(struct filemap_ra_fixture *fixture,
				   pgoff_t index)
{
	struct folio *folio = folio_alloc(GFP_KERNEL, 0);

	if (!folio)
		return;
	if (filemap_add_folio(fixture->mapping, folio, index, GFP_KERNEL) !=
	    0) {
		folio_put(folio);
		return;
	}
	folio_unlock(folio);
	folio_put(folio);
}

static void filemap_ra_test_initial_window(struct kunit *test)
{
	struct filemap_ra_fixture *fixture;
	struct folio *folio;
	DEFINE_READAHEAD(ractl, NULL, NULL, NULL, 0);

	fixture = filemap_ra_fixture_create(test);
	filemap_ra_reset_state(fixture);
	ractl.file = fixture->file;
	ractl.mapping = fixture->mapping;
	ractl.ra = &fixture->file->f_ra;
	ractl._index = 0;
	page_cache_sync_ra(&ractl, 4);

	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fixture->attempts));
	KUNIT_EXPECT_EQ(test, 16, atomic_read(&fixture->pages_read));
	KUNIT_EXPECT_EQ(test, 16L, fixture->mapping->nrpages);
	KUNIT_EXPECT_EQ(test, 0L, fixture->file->f_ra.start);
	KUNIT_EXPECT_EQ(test, 16U, fixture->file->f_ra.size);
	KUNIT_EXPECT_EQ(test, 12U, fixture->file->f_ra.async_size);

	folio = filemap_get_folio(fixture->mapping, 4);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, folio);
	KUNIT_EXPECT_TRUE(test, folio_test_readahead(folio));
	folio_put(folio);
}

static void filemap_ra_test_async_advance(struct kunit *test)
{
	struct filemap_ra_fixture *fixture;
	struct folio *folio;
	unsigned int expected_order;
	DEFINE_READAHEAD(ractl, NULL, NULL, NULL, 0);

	fixture = filemap_ra_fixture_create(test);
	filemap_ra_reset_state(fixture);
	ractl.file = fixture->file;
	ractl.mapping = fixture->mapping;
	ractl.ra = &fixture->file->f_ra;
	page_cache_sync_ra(&ractl, 4);

	folio = filemap_get_folio(fixture->mapping, 4);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, folio);
	KUNIT_ASSERT_TRUE(test, folio_test_readahead(folio));

	ractl._index = 4;
	page_cache_async_ra(&ractl, folio, 1);
	KUNIT_EXPECT_FALSE(test, folio_test_readahead(folio));
	folio_put(folio);

	KUNIT_EXPECT_EQ(test, 2, atomic_read(&fixture->attempts));
	KUNIT_EXPECT_EQ(test, 48, atomic_read(&fixture->pages_read));
	KUNIT_EXPECT_EQ(test, 48L, fixture->mapping->nrpages);
	KUNIT_EXPECT_EQ(test, 16L, fixture->file->f_ra.start);
	KUNIT_EXPECT_EQ(test, 32U, fixture->file->f_ra.size);
	KUNIT_EXPECT_EQ(test, 32U, fixture->file->f_ra.async_size);
	expected_order =
		mapping_large_folio_support(fixture->mapping) ?
			min_t(unsigned int, 2,
			      mapping_max_folio_order(fixture->mapping)) :
			0U;
	KUNIT_EXPECT_EQ(test, expected_order, fixture->file->f_ra.order);

	folio = filemap_get_folio(fixture->mapping, 16);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, folio);
	KUNIT_EXPECT_TRUE(test, folio_test_readahead(folio));
	folio_put(folio);
}

static void filemap_ra_test_failure_retry(struct kunit *test)
{
	struct filemap_ra_fixture *fixture;
	DEFINE_READAHEAD(ractl, NULL, NULL, NULL, 0);

	fixture = filemap_ra_fixture_create(test);
	filemap_ra_reset_state(fixture);
	ractl.file = fixture->file;
	ractl.mapping = fixture->mapping;
	ractl.ra = &fixture->file->f_ra;

	fixture->fail_readahead = true;
	page_cache_sync_ra(&ractl, 4);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fixture->attempts));
	KUNIT_EXPECT_EQ(test, 0L, fixture->mapping->nrpages);

	fixture->fail_readahead = false;
	filemap_ra_reset_state(fixture);
	ractl._index = 0;
	page_cache_sync_ra(&ractl, 4);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&fixture->attempts));
	KUNIT_EXPECT_EQ(test, 16, atomic_read(&fixture->pages_read));
	KUNIT_EXPECT_EQ(test, 16L, fixture->mapping->nrpages);
}

static void filemap_ra_test_end_of_file(struct kunit *test)
{
	struct filemap_ra_fixture *fixture;
	struct folio *folio;
	DEFINE_READAHEAD(ractl, NULL, NULL, NULL, 0);

	fixture = filemap_ra_fixture_create(test);
	filemap_ra_reset_state(fixture);
	i_size_write(fixture->mapping->host, 10 * PAGE_SIZE);
	ractl.file = fixture->file;
	ractl.mapping = fixture->mapping;
	ractl.ra = &fixture->file->f_ra;
	ractl._index = 8;
	page_cache_sync_ra(&ractl, 4);

	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fixture->attempts));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&fixture->pages_read));
	KUNIT_EXPECT_EQ(test, 2L, fixture->mapping->nrpages);
	folio = filemap_get_folio(fixture->mapping, 8);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, folio);
	KUNIT_EXPECT_FALSE(test, folio_test_readahead(folio));
	folio_put(folio);
	folio = filemap_get_folio(fixture->mapping, 9);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, folio);
	KUNIT_EXPECT_FALSE(test, folio_test_readahead(folio));
	folio_put(folio);
}

static void filemap_ra_test_async_writeback(struct kunit *test)
{
	struct filemap_ra_fixture *fixture;
	struct folio *folio;
	loff_t original_start;
	unsigned int original_size;
	DEFINE_READAHEAD(ractl, NULL, NULL, NULL, 7);

	fixture = filemap_ra_fixture_create(test);
	filemap_ra_reset_state(fixture);
	folio = folio_alloc(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, folio);
	KUNIT_ASSERT_EQ(test, 0,
			filemap_add_folio(fixture->mapping, folio, 7,
					  GFP_KERNEL));
	folio_set_readahead(folio);
	__folio_start_writeback(folio, true);

	fixture->file->f_ra.start = 0;
	fixture->file->f_ra.size = 16;
	fixture->file->f_ra.async_size = 16;
	original_start = fixture->file->f_ra.start;
	original_size = fixture->file->f_ra.size;
	ractl.file = fixture->file;
	ractl.mapping = fixture->mapping;
	ractl.ra = &fixture->file->f_ra;
	page_cache_async_ra(&ractl, folio, 1);

	KUNIT_EXPECT_EQ(test, 0, atomic_read(&fixture->attempts));
	KUNIT_EXPECT_EQ(test, original_start, fixture->file->f_ra.start);
	KUNIT_EXPECT_EQ(test, original_size, fixture->file->f_ra.size);
	KUNIT_EXPECT_TRUE(test, folio_test_readahead(folio));

	folio_end_writeback(folio);
	folio_clear_readahead(folio);
	filemap_remove_folio(folio);
	folio_put(folio);
}

static void filemap_ra_test_interleaved(struct kunit *test)
{
	struct filemap_ra_fixture *fixture;
	struct folio *folio;
	pgoff_t index;
	DEFINE_READAHEAD(ractl, NULL, NULL, NULL, 0);

	fixture = filemap_ra_fixture_create(test);
	filemap_ra_reset_state(fixture);
	for (index = 20; index <= 30; index++)
		filemap_ra_insert_page(fixture, index);

	folio = filemap_get_folio(fixture->mapping, 20);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, folio);
	folio_set_readahead(folio);

	fixture->file->f_ra.start = 10;
	fixture->file->f_ra.size = 8;
	fixture->file->f_ra.async_size = 3;
	ractl.file = fixture->file;
	ractl.mapping = fixture->mapping;
	ractl.ra = &fixture->file->f_ra;
	ractl._index = 20;
	page_cache_async_ra(&ractl, folio, 1);
	folio_put(folio);

	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fixture->attempts));
	KUNIT_EXPECT_EQ(test, 21, atomic_read(&fixture->pages_read));
	KUNIT_EXPECT_EQ(test, 31L, fixture->file->f_ra.start);
	KUNIT_EXPECT_EQ(test, 21U, fixture->file->f_ra.size);
	KUNIT_EXPECT_EQ(test, 21U, fixture->file->f_ra.async_size);
	folio = filemap_get_folio(fixture->mapping, 20);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, folio);
	KUNIT_EXPECT_FALSE(test, folio_test_readahead(folio));
	folio_put(folio);
}

static void filemap_ra_test_forced(struct kunit *test)
{
	struct filemap_ra_fixture *fixture;
	DEFINE_READAHEAD(ractl, NULL, NULL, NULL, 100);

	fixture = filemap_ra_fixture_create(test);
	filemap_ra_reset_state(fixture);
	fixture->file->f_mode |= FMODE_RANDOM;
	ractl.file = fixture->file;
	ractl.mapping = fixture->mapping;
	ractl.ra = &fixture->file->f_ra;
	page_cache_sync_ra(&ractl, 200);

	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fixture->attempts));
	KUNIT_EXPECT_EQ(test, 128, atomic_read(&fixture->pages_read));
	KUNIT_EXPECT_EQ(test, 128L, fixture->mapping->nrpages);
	KUNIT_EXPECT_EQ(test, 0U, fixture->file->f_ra.size);
}

static int filemap_ra_worker(void *data)
{
	struct filemap_ra_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < FILEMAP_RA_TEST_ITERATIONS;
	     iteration++) {
		struct filemap_ra_fixture fixture;
		DEFINE_READAHEAD(ractl, NULL, NULL, NULL, 0);

		if (filemap_ra_fixture_init(&fixture) != 0) {
			atomic_inc(&worker->errors);
			break;
		}
		filemap_ra_reset_state(&fixture);
		ractl.file = fixture.file;
		ractl.mapping = fixture.mapping;
		ractl.ra = &fixture.file->f_ra;
		page_cache_sync_ra(&ractl, 4);
		if (atomic_read(&fixture.pages_read) != 16 ||
		    fixture.mapping->nrpages != 16)
			atomic_inc(&worker->errors);
		filemap_ra_fixture_destroy(&fixture);
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void filemap_ra_test_concurrent(struct kunit *test)
{
	struct filemap_ra_worker workers[FILEMAP_RA_TEST_WORKERS] = {};
	struct task_struct *tasks[FILEMAP_RA_TEST_WORKERS] = {};
	bool timed_out = false;
	unsigned int index;

	for (index = 0; index < FILEMAP_RA_TEST_WORKERS; index++) {
		workers[index].id = index;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(filemap_ra_worker, &workers[index],
					   "filemap-ra-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < FILEMAP_RA_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done, 5 * HZ))
			timed_out = true;
	}
	for (index = 0; index < FILEMAP_RA_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case filemap_readahead_test_cases[] = {
	KUNIT_CASE(filemap_ra_test_initial_window),
	KUNIT_CASE(filemap_ra_test_async_advance),
	KUNIT_CASE(filemap_ra_test_failure_retry),
	KUNIT_CASE(filemap_ra_test_end_of_file),
	KUNIT_CASE(filemap_ra_test_async_writeback),
	KUNIT_CASE(filemap_ra_test_interleaved),
	KUNIT_CASE(filemap_ra_test_forced),
	KUNIT_CASE(filemap_ra_test_concurrent),
	{}
};

static struct kunit_suite filemap_readahead_test_suite = {
	.name = "filemap_readahead",
	.test_cases = filemap_readahead_test_cases,
};

kunit_test_suite(filemap_readahead_test_suite);

MODULE_DESCRIPTION("KUnit tests for filemap readahead policy");
MODULE_LICENSE("GPL");
