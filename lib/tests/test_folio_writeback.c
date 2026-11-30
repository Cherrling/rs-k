// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/file.h>
#include <linux/folio-writeback-rust.h>
#include <linux/fs.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/pagemap.h>
#include <linux/sched.h>
#include <linux/shmem_fs.h>
#include <linux/writeback.h>

#define FOLIO_WRITEBACK_TEST_WORKERS 4
#define FOLIO_WRITEBACK_TEST_ITERATIONS 64

struct folio_writeback_fixture {
	struct file *file;
	struct address_space *mapping;
	struct folio *folio;
	const struct address_space_operations *original_aops;
};

struct folio_writeback_waiter {
	struct folio *folio;
	struct completion done;
};

struct folio_writeback_worker {
	struct folio *folio;
	atomic_t updates;
};

static bool folio_writeback_test_dirty_folio(struct address_space *mapping,
					     struct folio *folio)
{
	return filemap_dirty_folio(mapping, folio);
}

static const struct address_space_operations folio_writeback_test_aops = {
	.dirty_folio = folio_writeback_test_dirty_folio,
};

static void folio_writeback_fixture_destroy(void *data)
{
	struct folio_writeback_fixture *fixture = data;

	if (!fixture->folio)
		goto out_file;

	if (folio_test_writeback(fixture->folio))
		folio_end_writeback_no_dropbehind(fixture->folio);
	if (folio_test_dirty(fixture->folio))
		__folio_cancel_dirty(fixture->folio);
	if (!folio_test_locked(fixture->folio))
		folio_lock(fixture->folio);
	if (fixture->folio->mapping)
		filemap_remove_folio(fixture->folio);
	folio_put(fixture->folio);

out_file:
	if (fixture->mapping && fixture->original_aops)
		fixture->mapping->a_ops = fixture->original_aops;
	if (fixture->file)
		fput(fixture->file);
}

static struct folio_writeback_fixture *
folio_writeback_fixture_create(struct kunit *test)
{
	struct folio_writeback_fixture *fixture;
	int ret;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, folio_writeback_fixture_destroy,
					 fixture));

	fixture->file = shmem_file_setup("[folio-writeback]", PAGE_SIZE,
					 EMPTY_VMA_FLAGS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, fixture->file);
	fixture->mapping = fixture->file->f_mapping;
	fixture->original_aops = fixture->mapping->a_ops;
	fixture->mapping->a_ops = &folio_writeback_test_aops;
	fixture->folio = folio_alloc(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, fixture->folio);
	folio_mark_uptodate(fixture->folio);

	ret = filemap_add_folio(fixture->mapping, fixture->folio, 0,
				GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, folio_test_locked(fixture->folio));
	return fixture;
}

static int folio_writeback_wait_thread(void *data)
{
	struct folio_writeback_waiter *waiter = data;

	folio_wait_writeback(waiter->folio);
	complete(&waiter->done);
	return 0;
}

static int folio_writeback_dirty_thread(void *data)
{
	struct folio_writeback_worker *worker = data;

	while (!kthread_should_stop()) {
		folio_mark_dirty(worker->folio);
		atomic_inc(&worker->updates);
		cpu_relax();
	}
	return 0;
}

static void folio_writeback_test_branch_selection(struct kunit *test)
{
#ifdef CONFIG_RUST_FOLIO_WRITEBACK
	unsigned int mask;

	mask = rust_folio_writeback_test_branch_mask(true, true, true, false,
						     false);
	KUNIT_EXPECT_TRUE(test, mask & FOLIO_WRITEBACK_BRANCH_MARK_CALLBACK);
	KUNIT_EXPECT_TRUE(test, mask & FOLIO_WRITEBACK_BRANCH_CLEAN_ACCOUNTED);
	KUNIT_EXPECT_TRUE(test, mask & FOLIO_WRITEBACK_BRANCH_START_TAGS);
	KUNIT_EXPECT_TRUE(test, mask & FOLIO_WRITEBACK_BRANCH_CLEAR_DIRTY_TAG);
	KUNIT_EXPECT_TRUE(test, mask & FOLIO_WRITEBACK_BRANCH_CLEAR_TOWRITE);

	mask = rust_folio_writeback_test_branch_mask(false, false, false, true,
						     true);
	KUNIT_EXPECT_TRUE(test, mask & FOLIO_WRITEBACK_BRANCH_MARK_NOOP);
	KUNIT_EXPECT_FALSE(test, mask & FOLIO_WRITEBACK_BRANCH_CLEAN_ACCOUNTED);
	KUNIT_EXPECT_FALSE(test, mask & FOLIO_WRITEBACK_BRANCH_START_TAGS);
	KUNIT_EXPECT_FALSE(test, mask & FOLIO_WRITEBACK_BRANCH_CLEAR_DIRTY_TAG);
	KUNIT_EXPECT_FALSE(test, mask & FOLIO_WRITEBACK_BRANCH_CLEAR_TOWRITE);
#endif
}

static void folio_writeback_test_dirty_lifecycle(struct kunit *test)
{
	struct folio_writeback_fixture *fixture;
	struct folio *folio;

	fixture = folio_writeback_fixture_create(test);
	folio = fixture->folio;
	KUNIT_EXPECT_FALSE(test, folio_test_dirty(folio));

	KUNIT_EXPECT_TRUE(test, folio_mark_dirty(folio));
	KUNIT_EXPECT_TRUE(test, folio_test_dirty(folio));
	KUNIT_EXPECT_TRUE(test, xa_get_mark(&fixture->mapping->i_pages, 0,
					    PAGECACHE_TAG_DIRTY));
	KUNIT_EXPECT_FALSE(test, folio_mark_dirty(folio));

	KUNIT_EXPECT_TRUE(test, folio_clear_dirty_for_io(folio));
	KUNIT_EXPECT_FALSE(test, folio_test_dirty(folio));
	KUNIT_EXPECT_TRUE(test, xa_get_mark(&fixture->mapping->i_pages, 0,
					    PAGECACHE_TAG_DIRTY));

	__folio_cancel_dirty(folio);
	KUNIT_EXPECT_FALSE(test, folio_test_dirty(folio));
}

static void folio_writeback_test_truncation_failure(struct kunit *test)
{
	struct folio_writeback_fixture *fixture;
	struct address_space *mapping;
	struct folio *folio;

	fixture = folio_writeback_fixture_create(test);
	mapping = fixture->mapping;
	folio = fixture->folio;

	filemap_remove_folio(folio);
	KUNIT_EXPECT_NULL(test, folio->mapping);
	__folio_mark_dirty(folio, mapping, 1);
	KUNIT_EXPECT_FALSE(test, folio_test_dirty(folio));
	KUNIT_EXPECT_FALSE(test, xa_get_mark(&mapping->i_pages, 0,
					     PAGECACHE_TAG_DIRTY));
}

static void folio_writeback_test_lock_and_unmapped(struct kunit *test)
{
	struct folio_writeback_fixture *fixture;
	struct folio *unmapped;
	struct folio *folio;

	fixture = folio_writeback_fixture_create(test);
	folio = fixture->folio;
	folio_unlock(folio);
	KUNIT_EXPECT_TRUE(test, folio_mark_dirty_lock(folio));
	KUNIT_EXPECT_TRUE(test, folio_test_dirty(folio));

	unmapped = folio_alloc(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, unmapped);
	KUNIT_EXPECT_NULL(test, unmapped->mapping);
	KUNIT_EXPECT_TRUE(test, folio_mark_dirty(unmapped));
	KUNIT_EXPECT_TRUE(test, folio_test_dirty(unmapped));
	folio_clear_dirty(unmapped);
	folio_put(unmapped);
}

static void folio_writeback_test_redirty(struct kunit *test)
{
	struct folio_writeback_fixture *fixture;
	struct writeback_control wbc = {};
	struct folio *folio;

	fixture = folio_writeback_fixture_create(test);
	folio = fixture->folio;

	KUNIT_EXPECT_TRUE(test, folio_redirty_for_writepage(&wbc, folio));
	KUNIT_EXPECT_EQ(test, folio_nr_pages(folio), wbc.pages_skipped);
	KUNIT_EXPECT_TRUE(test, folio_test_dirty(folio));
	KUNIT_EXPECT_TRUE(test, xa_get_mark(&fixture->mapping->i_pages, 0,
					    PAGECACHE_TAG_DIRTY));
}

static void folio_writeback_test_start_end(struct kunit *test)
{
	struct folio_writeback_fixture *fixture;
	struct folio *folio;
	bool keep_write;
	int i;

	fixture = folio_writeback_fixture_create(test);
	folio = fixture->folio;

	for (i = 0; i < FOLIO_WRITEBACK_TEST_ITERATIONS; i++) {
		keep_write = i % 2;
		KUNIT_ASSERT_TRUE(test, folio_mark_dirty(folio));
		KUNIT_ASSERT_TRUE(test, folio_clear_dirty_for_io(folio));
		xa_set_mark(&fixture->mapping->i_pages, 0,
			    PAGECACHE_TAG_TOWRITE);
		__folio_start_writeback(folio, keep_write);
		KUNIT_EXPECT_TRUE(test, folio_test_writeback(folio));
		KUNIT_EXPECT_TRUE(test,
				  xa_get_mark(&fixture->mapping->i_pages, 0,
					      PAGECACHE_TAG_WRITEBACK));
		KUNIT_EXPECT_FALSE(test, xa_get_mark(&fixture->mapping->i_pages,
						     0, PAGECACHE_TAG_DIRTY));
		KUNIT_EXPECT_EQ(test, keep_write,
				xa_get_mark(&fixture->mapping->i_pages, 0,
					    PAGECACHE_TAG_TOWRITE));

		folio_end_writeback_no_dropbehind(folio);
		KUNIT_EXPECT_FALSE(test, folio_test_writeback(folio));
		KUNIT_EXPECT_FALSE(test,
				   xa_get_mark(&fixture->mapping->i_pages, 0,
					       PAGECACHE_TAG_WRITEBACK));
	}
}

static void folio_writeback_test_public_completion(struct kunit *test)
{
	struct folio_writeback_fixture *fixture;
	struct folio *folio;

	fixture = folio_writeback_fixture_create(test);
	folio = fixture->folio;

	__folio_start_writeback(folio, true);
	KUNIT_ASSERT_TRUE(test, folio_test_writeback(folio));
	folio_end_writeback(folio);
	KUNIT_EXPECT_FALSE(test, folio_test_writeback(folio));
	KUNIT_EXPECT_FALSE(test, xa_get_mark(&fixture->mapping->i_pages, 0,
					     PAGECACHE_TAG_WRITEBACK));
}

static void folio_writeback_test_waiter_wakeup(struct kunit *test)
{
	struct folio_writeback_waiter waiter = {};
	struct folio_writeback_fixture *fixture;
	struct task_struct *task;
	unsigned long timeout;

	fixture = folio_writeback_fixture_create(test);
	waiter.folio = fixture->folio;
	init_completion(&waiter.done);

	__folio_start_writeback(waiter.folio, false);
	task = kthread_run(folio_writeback_wait_thread, &waiter,
			   "folio-wb-wait");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	msleep(20);
	KUNIT_EXPECT_FALSE(test, completion_done(&waiter.done));

	folio_end_writeback_no_dropbehind(waiter.folio);
	timeout = wait_for_completion_timeout(&waiter.done, 2 * HZ);
	KUNIT_EXPECT_GT(test, timeout, 0);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(task));
}

static void folio_writeback_test_concurrent_dirty(struct kunit *test)
{
	struct folio_writeback_worker workers[FOLIO_WRITEBACK_TEST_WORKERS] = {};
	struct folio_writeback_fixture *fixture;
	struct task_struct *tasks[FOLIO_WRITEBACK_TEST_WORKERS] = {};
	struct folio *folio;
	int i;

	fixture = folio_writeback_fixture_create(test);
	folio = fixture->folio;

	for (i = 0; i < FOLIO_WRITEBACK_TEST_WORKERS; i++) {
		workers[i].folio = folio;
		tasks[i] = kthread_run(folio_writeback_dirty_thread,
				       &workers[i], "folio-wb-dirty");
		if (IS_ERR_OR_NULL(tasks[i])) {
			while (i--)
				kthread_stop(tasks[i]);
			KUNIT_FAIL(test, "failed to start dirty worker");
			return;
		}
	}

	msleep(100);
	for (i = 0; i < FOLIO_WRITEBACK_TEST_WORKERS; i++) {
		KUNIT_EXPECT_GT(test, atomic_read(&workers[i].updates), 0);
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[i]));
	}

	KUNIT_EXPECT_TRUE(test, folio_test_dirty(folio));
	KUNIT_EXPECT_TRUE(test, folio_clear_dirty_for_io(folio));
}

static struct kunit_case folio_writeback_test_cases[] = {
	KUNIT_CASE(folio_writeback_test_branch_selection),
	KUNIT_CASE(folio_writeback_test_dirty_lifecycle),
	KUNIT_CASE(folio_writeback_test_truncation_failure),
	KUNIT_CASE(folio_writeback_test_lock_and_unmapped),
	KUNIT_CASE(folio_writeback_test_redirty),
	KUNIT_CASE(folio_writeback_test_start_end),
	KUNIT_CASE(folio_writeback_test_public_completion),
	KUNIT_CASE(folio_writeback_test_waiter_wakeup),
	KUNIT_CASE(folio_writeback_test_concurrent_dirty),
	{}
};

static struct kunit_suite folio_writeback_test_suite = {
	.name = "folio_writeback",
	.test_cases = folio_writeback_test_cases,
};

kunit_test_suite(folio_writeback_test_suite);

MODULE_DESCRIPTION("KUnit tests for folio dirty and writeback state");
