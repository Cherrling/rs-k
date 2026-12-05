// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/folio_batch.h>
#include <linux/fs.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/mm_inline.h>
#include <linux/pagemap.h>
#include <linux/page-flags.h>
#include <linux/reclaim-migration-writeback-state-rust.h>
#include <linux/sched.h>
#include <linux/shmem_fs.h>
#include <linux/swap.h>

#include "../../mm/internal.h"
#include "../../mm/swap.h"

#define RECLAIM_STATE_TEST_TIMEOUT (30 * HZ)
#define RECLAIM_STATE_TEST_WORKERS 4
#define RECLAIM_STATE_TEST_ITERATIONS 128

static atomic_t reclaim_state_test_free_count = ATOMIC_INIT(0);

struct reclaim_state_fixture {
	struct file *file;
	struct address_space *mapping;
	struct folio *folio;
	const struct address_space_operations *original_aops;
};

struct reclaim_state_worker {
	struct completion done;
	atomic_t errors;
};

static void reclaim_state_test_free_folio(struct folio *folio)
{
	atomic_inc(&reclaim_state_test_free_count);
}

static const struct address_space_operations reclaim_state_test_aops = {
	.free_folio = reclaim_state_test_free_folio,
};

static void reclaim_state_fixture_destroy(void *data)
{
	struct reclaim_state_fixture *fixture = data;

	if (fixture->folio) {
		if (!folio_test_locked(fixture->folio))
			folio_lock(fixture->folio);
		if (folio_test_writeback(fixture->folio))
			folio_end_writeback(fixture->folio);
		if (folio_test_dirty(fixture->folio))
			__folio_cancel_dirty(fixture->folio);
		if (fixture->folio->mapping)
			filemap_remove_folio(fixture->folio);
		folio_put(fixture->folio);
	}
	if (fixture->mapping && fixture->original_aops)
		fixture->mapping->a_ops = fixture->original_aops;
	if (fixture->file)
		fput(fixture->file);
}

static struct reclaim_state_fixture *
reclaim_state_fixture_create(struct kunit *test)
{
	struct reclaim_state_fixture *fixture;
	int ret;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, reclaim_state_fixture_destroy,
					 fixture));

	fixture->file =
		shmem_file_setup("[reclaim-state]", PAGE_SIZE, EMPTY_VMA_FLAGS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, fixture->file);
	fixture->mapping = fixture->file->f_mapping;
	fixture->original_aops = fixture->mapping->a_ops;
	fixture->mapping->a_ops = &reclaim_state_test_aops;

	fixture->folio = folio_alloc(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, fixture->folio);
	folio_mark_uptodate(fixture->folio);

	ret = filemap_add_folio(fixture->mapping, fixture->folio, 0,
				GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, 0, ret);
	lru_add_drain_all();
	folio_put(fixture->folio);
	KUNIT_ASSERT_TRUE(test, folio_isolate_lru(fixture->folio));
	KUNIT_ASSERT_TRUE(test, folio_test_locked(fixture->folio));
	return fixture;
}

static void reclaim_state_test_remove_mapping_success(struct kunit *test)
{
	struct reclaim_state_fixture *fixture;

	atomic_set(&reclaim_state_test_free_count, 0);
	fixture = reclaim_state_fixture_create(test);

	KUNIT_ASSERT_EQ(test, 2, folio_ref_count(fixture->folio));
	KUNIT_EXPECT_EQ(test, 1,
			remove_mapping(fixture->mapping, fixture->folio));
	KUNIT_EXPECT_PTR_EQ(test, NULL, fixture->folio->mapping);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&reclaim_state_test_free_count));
}

static void reclaim_state_test_remove_mapping_busy(struct kunit *test)
{
	struct reclaim_state_fixture *fixture;

	atomic_set(&reclaim_state_test_free_count, 0);
	fixture = reclaim_state_fixture_create(test);

	folio_get(fixture->folio);
	KUNIT_EXPECT_EQ(test, 0,
			remove_mapping(fixture->mapping, fixture->folio));
	KUNIT_EXPECT_PTR_EQ(test, fixture->mapping, fixture->folio->mapping);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&reclaim_state_test_free_count));
	folio_put(fixture->folio);
}

static void reclaim_state_test_remove_mapping_dirty(struct kunit *test)
{
	struct reclaim_state_fixture *fixture;

	atomic_set(&reclaim_state_test_free_count, 0);
	fixture = reclaim_state_fixture_create(test);

	folio_set_dirty(fixture->folio);
	KUNIT_EXPECT_EQ(test, 0,
			remove_mapping(fixture->mapping, fixture->folio));
	KUNIT_EXPECT_PTR_EQ(test, fixture->mapping, fixture->folio->mapping);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&reclaim_state_test_free_count));
	__folio_cancel_dirty(fixture->folio);
}

static struct folio *reclaim_state_test_lru_folio(struct kunit *test,
						  struct address_space *mapping)
{
	struct page *page;
	struct folio *folio;

	page = alloc_pages(GFP_KERNEL | __GFP_MOVABLE | __GFP_COMP, 0);
	KUNIT_ASSERT_NOT_NULL(test, page);
	folio = page_folio(page);
	folio_get(folio);

	mapping_set_unevictable(mapping);
	folio->mapping = mapping;
	folio_add_lru(folio);
	lru_add_drain_all();
	KUNIT_ASSERT_TRUE(test, folio_test_lru(folio));
	KUNIT_ASSERT_TRUE(test, folio_test_unevictable(folio));
	mapping_clear_unevictable(mapping);
	return folio;
}

static void reclaim_state_test_check_move_unevictable(struct kunit *test)
{
	struct address_space mapping = {};
	struct folio_batch fbatch;
	struct folio *folio;

	folio = reclaim_state_test_lru_folio(test, &mapping);
	folio_batch_init(&fbatch);
	folio_batch_add(&fbatch, folio);

	check_move_unevictable_folios(&fbatch);

	KUNIT_EXPECT_TRUE(test, folio_test_lru(folio));
	KUNIT_EXPECT_FALSE(test, folio_test_unevictable(folio));
	KUNIT_ASSERT_TRUE(test, folio_isolate_lru(folio));
	folio->mapping = NULL;
	folio_put(folio);
	folio_put(folio);
	folio_put(folio);
}

static void reclaim_state_test_check_move_not_lru(struct kunit *test)
{
	struct folio_batch fbatch;
	struct page *page;
	struct folio *folio;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	folio = page_folio(page);
	folio_batch_init(&fbatch);
	folio_batch_add(&fbatch, folio);

	check_move_unevictable_folios(&fbatch);

	KUNIT_EXPECT_FALSE(test, folio_test_lru(folio));
	__free_page(page);
}

static void reclaim_state_test_free_swap_rejects(struct kunit *test)
{
	struct page *page;
	struct folio *folio;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	folio = page_folio(page);
	folio_lock(folio);

	KUNIT_EXPECT_FALSE(test, folio_free_swap(folio));

	folio_set_swapbacked(folio);
	folio_set_swapcache(folio);
	folio_start_writeback(folio);
	KUNIT_EXPECT_FALSE(test, folio_free_swap(folio));

	folio_end_writeback(folio);
	folio_clear_swapcache(folio);
	folio_clear_swapbacked(folio);
	folio_unlock(folio);
	__free_page(page);
}

static void reclaim_state_test_free_swap_success(struct kunit *test)
{
	struct page *page;
	struct folio *folio;

	if (get_nr_swap_pages() <= 0)
		kunit_skip(test,
			   "successful swap release needs an active swap area");

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	folio = page_folio(page);
	folio_lock(folio);
	folio_mark_uptodate(folio);
	folio_set_swapbacked(folio);
#ifdef CONFIG_RUST_RECLAIM_MIGRATION_WRITEBACK_STATE
	rust_reclaim_migration_writeback_state_test_reset();
#endif

	KUNIT_ASSERT_EQ(test, 0, folio_alloc_swap(folio));
	KUNIT_ASSERT_TRUE(test, folio_test_swapcache(folio));
	KUNIT_EXPECT_TRUE(test, folio_free_swap(folio));
	KUNIT_EXPECT_FALSE(test, folio_test_swapcache(folio));
	KUNIT_EXPECT_TRUE(test, folio_test_dirty(folio));

#ifdef CONFIG_RUST_RECLAIM_MIGRATION_WRITEBACK_STATE
	KUNIT_EXPECT_EQ(test, 1,
			rust_reclaim_migration_writeback_state_test_count(
				RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_FREE));
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_reclaim_migration_writeback_state_test_count(
			RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_FREE_CHECK));
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_reclaim_migration_writeback_state_test_count(
			RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_FREE_SWAPPED));
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_reclaim_migration_writeback_state_test_count(
			RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_FREE_COMMIT));
#endif

	folio_unlock(folio);
	__free_page(page);
}

#if defined(CONFIG_RUST_RECLAIM_MIGRATION_WRITEBACK_STATE) && \
	defined(CONFIG_SWAP)
static void reclaim_state_test_stage_order(struct kunit *test)
{
	struct page *page;
	struct folio *folio;
	unsigned int stage;
	unsigned int expected;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	folio = page_folio(page);
	folio_lock(folio);
	rust_reclaim_migration_writeback_state_test_reset();

	KUNIT_EXPECT_FALSE(test, folio_free_swap(folio));
	folio_set_swapbacked(folio);
	folio_set_swapcache(folio);
	folio_start_writeback(folio);
	KUNIT_EXPECT_FALSE(test, folio_free_swap(folio));
	folio_end_writeback(folio);
	rust_reclaim_migration_writeback_state_test_force_maybe_swapped(true);
	KUNIT_EXPECT_FALSE(test, folio_free_swap(folio));
	KUNIT_EXPECT_EQ(test, 3,
			rust_reclaim_migration_writeback_state_test_count(
				RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_FREE));
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_reclaim_migration_writeback_state_test_count(
			RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_FREE_SWAPPED));
	folio_clear_swapcache(folio);
	folio_clear_swapbacked(folio);

	for (stage = 0; stage < RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_COUNT;
	     stage++) {
		switch (stage) {
		case RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_FREE:
		case RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_FREE_CHECK:
			expected = 3;
			break;
		case RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_FREE_SWAPPED:
			expected = 1;
			break;
		default:
			expected = 0;
			break;
		}
		KUNIT_EXPECT_EQ(
			test, expected,
			rust_reclaim_migration_writeback_state_test_count(
				stage));
	}
	stage = RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_COUNT;
	KUNIT_EXPECT_EQ(
		test, 0,
		rust_reclaim_migration_writeback_state_test_count(stage));

	folio_unlock(folio);
	__free_page(page);
}
#endif

static int reclaim_state_worker(void *data)
{
	struct reclaim_state_worker *worker = data;
	struct folio_batch fbatch;
	struct page *page;
	struct folio *folio;
	unsigned int iteration;

	page = alloc_page(GFP_KERNEL);
	if (!page) {
		atomic_inc(&worker->errors);
		complete(&worker->done);
		return 0;
	}
	folio = page_folio(page);
	folio_batch_init(&fbatch);
	folio_batch_add(&fbatch, folio);

	for (iteration = 0; iteration < RECLAIM_STATE_TEST_ITERATIONS;
	     iteration++) {
		check_move_unevictable_folios(&fbatch);
		if (folio_test_lru(folio))
			atomic_inc(&worker->errors);
	}

	__free_page(page);
	complete(&worker->done);
	return 0;
}

static void reclaim_state_test_concurrent(struct kunit *test)
{
	struct reclaim_state_worker workers[RECLAIM_STATE_TEST_WORKERS];
	struct task_struct *tasks[RECLAIM_STATE_TEST_WORKERS];
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < 2)
		kunit_skip(test,
			   "concurrent reclaim state needs two online CPUs");

	memset(workers, 0, sizeof(workers));
	for (index = 0; index < RECLAIM_STATE_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		tasks[index] = kthread_run(reclaim_state_worker,
					   &workers[index], "reclaim-state-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < RECLAIM_STATE_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 RECLAIM_STATE_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < RECLAIM_STATE_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case reclaim_state_test_cases[] = {
	KUNIT_CASE(reclaim_state_test_remove_mapping_success),
	KUNIT_CASE(reclaim_state_test_remove_mapping_busy),
	KUNIT_CASE(reclaim_state_test_remove_mapping_dirty),
	KUNIT_CASE(reclaim_state_test_check_move_unevictable),
	KUNIT_CASE(reclaim_state_test_check_move_not_lru),
	KUNIT_CASE(reclaim_state_test_free_swap_rejects),
	KUNIT_CASE(reclaim_state_test_free_swap_success),
#if defined(CONFIG_RUST_RECLAIM_MIGRATION_WRITEBACK_STATE) && \
	defined(CONFIG_SWAP)
	KUNIT_CASE(reclaim_state_test_stage_order),
#endif
	KUNIT_CASE(reclaim_state_test_concurrent),
	{}
};

static struct kunit_suite reclaim_state_test_suite = {
	.name = "reclaim_migration_writeback_state",
	.test_cases = reclaim_state_test_cases,
};

kunit_test_suite(reclaim_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for reclaim and swap-release state");
MODULE_LICENSE("GPL");
