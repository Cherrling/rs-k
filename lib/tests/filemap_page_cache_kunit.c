// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/file.h>
#include <linux/filemap-page-cache-rust.h>
#include <linux/folio_batch.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/pagemap.h>
#include <linux/sched.h>
#include <linux/shmem_fs.h>

#define FILEMAP_TEST_TIMEOUT		(5 * HZ)
#define FILEMAP_TEST_WORKERS		4
#define FILEMAP_TEST_ITERATIONS		48
#define FILEMAP_TEST_INDEX_BASE		0x1000UL

struct filemap_test_worker {
	struct completion done;
	atomic_t errors;
	struct address_space *mapping;
	unsigned int id;
};

static struct file *filemap_test_file(struct kunit *test)
{
	struct file *file;

	file = shmem_file_setup("[filemap-page-cache]", PAGE_SIZE,
				EMPTY_VMA_FLAGS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, file);
	return file;
}

static void filemap_test_add_locked(struct kunit *test,
				    struct address_space *mapping,
				    struct folio *folio, pgoff_t index)
{
	int ret;

	ret = filemap_add_folio(mapping, folio, index, GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, folio_test_locked(folio));
	KUNIT_EXPECT_PTR_EQ(test, mapping, folio->mapping);
	lru_add_drain_all();
}

static void filemap_test_order_zero_roundtrip(struct kunit *test)
{
	struct address_space *mapping;
	struct folio *folio;
	struct file *file;
	long nrpages;

	file = filemap_test_file(test);
	mapping = file->f_mapping;
	nrpages = mapping->nrpages;
	folio = folio_alloc(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, folio);

	filemap_test_add_locked(test, mapping, folio, 0);
	KUNIT_EXPECT_EQ(test, 2, folio_ref_count(folio));
	KUNIT_EXPECT_EQ(test, nrpages + 1, mapping->nrpages);
	filemap_remove_folio(folio);
	KUNIT_EXPECT_EQ(test, 1, folio_ref_count(folio));
	KUNIT_EXPECT_EQ(test, nrpages, mapping->nrpages);
	folio_put(folio);
	fput(file);
}

static void filemap_test_direct_insert(struct kunit *test)
{
	struct address_space *mapping;
	struct folio *folio;
	struct file *file;
	int ret;

	file = filemap_test_file(test);
	mapping = file->f_mapping;
	folio = folio_alloc(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, folio);
	folio_lock(folio);
	ret = __filemap_add_folio(mapping, folio, 1, GFP_KERNEL, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_PTR_EQ(test, mapping, folio->mapping);
	KUNIT_EXPECT_EQ(test, 2, folio_ref_count(folio));
	filemap_remove_folio(folio);
	KUNIT_EXPECT_EQ(test, 1, folio_ref_count(folio));
	folio_put(folio);
	fput(file);
}

static void filemap_test_duplicate_rollback(struct kunit *test)
{
	struct address_space *mapping;
	struct folio *first;
	struct folio *second;
	struct file *file;
	int ret;

	file = filemap_test_file(test);
	mapping = file->f_mapping;
	first = folio_alloc(GFP_KERNEL, 0);
	second = folio_alloc(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);

	filemap_test_add_locked(test, mapping, first, 2);
	ret = filemap_add_folio(mapping, second, 2, GFP_KERNEL);
	KUNIT_EXPECT_EQ(test, -EEXIST, ret);
	KUNIT_EXPECT_EQ(test, 1, folio_ref_count(second));
	KUNIT_EXPECT_NULL(test, second->mapping);
	KUNIT_EXPECT_FALSE(test, folio_test_locked(second));
	folio_put(second);

	filemap_remove_folio(first);
	folio_put(first);
	fput(file);
}

static void filemap_test_lookup_existing(struct kunit *test)
{
	struct address_space *mapping;
	struct folio *found;
	struct folio *folio;
	struct file *file;

	file = filemap_test_file(test);
	mapping = file->f_mapping;
	folio = folio_alloc(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, folio);
	filemap_test_add_locked(test, mapping, folio, 3);
	folio_unlock(folio);

	found = filemap_get_folio(mapping, 3);
	KUNIT_ASSERT_PTR_EQ(test, folio, found);
	KUNIT_EXPECT_EQ(test, 3, folio_ref_count(folio));
	folio_put(found);

	folio_lock(folio);
	filemap_remove_folio(folio);
	folio_put(folio);
	fput(file);
}

static void filemap_test_missing_lookup(struct kunit *test)
{
	struct address_space *mapping;
	struct folio *folio;
	struct file *file;

	file = filemap_test_file(test);
	mapping = file->f_mapping;
	folio = __filemap_get_folio(mapping, 4, FGP_LOCK, 0);
	KUNIT_EXPECT_TRUE(test, IS_ERR(folio));
	KUNIT_EXPECT_EQ(test, -ENOENT, PTR_ERR(folio));
	fput(file);
}

static void filemap_test_create_lookup(struct kunit *test)
{
	struct address_space *mapping;
	struct folio *folio;
	struct file *file;
	fgf_t flags;
	long nrpages;

	file = filemap_test_file(test);
	mapping = file->f_mapping;
	nrpages = mapping->nrpages;
	flags = FGP_CREAT | FGP_LOCK | FGP_ACCESSED;
	folio = __filemap_get_folio(mapping, 5, flags, GFP_KERNEL);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, folio);
	KUNIT_EXPECT_TRUE(test, folio_test_locked(folio));
	KUNIT_EXPECT_TRUE(test, folio_test_referenced(folio));
	KUNIT_EXPECT_PTR_EQ(test, mapping, folio->mapping);
	KUNIT_EXPECT_EQ(test, nrpages + 1, mapping->nrpages);

	filemap_remove_folio(folio);
	KUNIT_EXPECT_EQ(test, nrpages, mapping->nrpages);
	folio_put(folio);
	fput(file);
}

static void filemap_test_nowait_lock(struct kunit *test)
{
	struct address_space *mapping;
	struct folio *found;
	struct folio *folio;
	struct file *file;

	file = filemap_test_file(test);
	mapping = file->f_mapping;
	folio = folio_alloc(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, folio);
	filemap_test_add_locked(test, mapping, folio, 6);

	found = __filemap_get_folio(mapping, 6, FGP_LOCK | FGP_NOWAIT, 0);
	KUNIT_EXPECT_TRUE(test, IS_ERR(found));
	KUNIT_EXPECT_EQ(test, -EAGAIN, PTR_ERR(found));

	filemap_remove_folio(folio);
	folio_put(folio);
	fput(file);
}

static void filemap_test_for_mmap_unlocks(struct kunit *test)
{
	struct address_space *mapping;
	struct folio *folio;
	struct file *file;
	fgf_t flags;

	file = filemap_test_file(test);
	mapping = file->f_mapping;
	flags = FGP_CREAT | FGP_LOCK | FGP_FOR_MMAP;
	folio = __filemap_get_folio(mapping, 7, flags, GFP_KERNEL);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, folio);
	KUNIT_EXPECT_FALSE(test, folio_test_locked(folio));

	folio_lock(folio);
	filemap_remove_folio(folio);
	folio_put(folio);
	fput(file);
}

static void filemap_test_order_fallback(struct kunit *test)
{
	struct address_space *mapping;
	struct folio *folio;
	struct file *file;
	fgf_t flags;

	file = filemap_test_file(test);
	mapping = file->f_mapping;
	flags = FGP_CREAT | FGP_LOCK | fgf_set_order(2 * PAGE_SIZE);
	folio = __filemap_get_folio(mapping, 9, flags, GFP_KERNEL);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, folio);
	KUNIT_EXPECT_EQ(test, 0, folio_order(folio));

	filemap_remove_folio(folio);
	folio_put(folio);
	fput(file);
}

static void filemap_test_large_folio(struct kunit *test)
{
	struct address_space *mapping;
	struct folio *folio;
	struct file *file;
	long nrpages;

	file = filemap_test_file(test);
	mapping = file->f_mapping;
	nrpages = mapping->nrpages;
	folio = filemap_alloc_folio(GFP_KERNEL, 1, NULL);
	KUNIT_ASSERT_NOT_NULL(test, folio);
	filemap_test_add_locked(test, mapping, folio, 10);
	KUNIT_EXPECT_EQ(test, 2, folio_nr_pages(folio));
	KUNIT_EXPECT_EQ(test, nrpages + 2, mapping->nrpages);
	filemap_remove_folio(folio);
	KUNIT_EXPECT_EQ(test, nrpages, mapping->nrpages);
	folio_put(folio);
	fput(file);
}

static void filemap_test_dontcache_lookup(struct kunit *test)
{
	struct address_space *mapping;
	struct folio *folio;
	struct file *file;
	int ret;

	file = filemap_test_file(test);
	mapping = file->f_mapping;
	folio = filemap_alloc_folio(GFP_KERNEL, 0, NULL);
	KUNIT_ASSERT_NOT_NULL(test, folio);
	__folio_set_dropbehind(folio);
	folio_lock(folio);
	ret = __filemap_add_folio(mapping, folio, 11, GFP_KERNEL, NULL);
	KUNIT_ASSERT_EQ(test, 0, ret);
	folio_unlock(folio);

	folio = filemap_get_folio(mapping, 11);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, folio);
	KUNIT_EXPECT_FALSE(test, folio_test_dropbehind(folio));
	folio_put(folio);

	folio = filemap_lock_folio(mapping, 11);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, folio);
	filemap_remove_folio(folio);
	folio_put(folio);
	fput(file);
}

#ifdef CONFIG_RUST_FILEMAP_PAGE_CACHE
static void filemap_test_failure_store(struct kunit *test)
{
	struct address_space *mapping;
	struct folio *folio;
	struct file *file;
	unsigned int count;
	int ret;

	file = filemap_test_file(test);
	mapping = file->f_mapping;
	folio = folio_alloc(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, folio);
	folio_lock(folio);

	rust_filemap_test_fail_next(RUST_FILEMAP_TEST_FAIL_STORE);
	count = rust_filemap_test_failure_count();
	ret = __filemap_add_folio(mapping, folio, 12, GFP_KERNEL, NULL);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, count + 1, rust_filemap_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1, folio_ref_count(folio));
	KUNIT_EXPECT_NULL(test, folio->mapping);
	folio_unlock(folio);
	folio_put(folio);
	fput(file);
}

static void filemap_test_failure_add_rollback(struct kunit *test)
{
	struct address_space *mapping;
	struct folio *folio;
	struct file *file;
	unsigned int count;
	int ret;

	file = filemap_test_file(test);
	mapping = file->f_mapping;
	folio = folio_alloc(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, folio);

	rust_filemap_test_fail_next(RUST_FILEMAP_TEST_FAIL_ADD);
	count = rust_filemap_test_failure_count();
	ret = filemap_add_folio(mapping, folio, 13, GFP_KERNEL);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, count + 1, rust_filemap_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1, folio_ref_count(folio));
	KUNIT_EXPECT_NULL(test, folio->mapping);
	KUNIT_EXPECT_FALSE(test, folio_test_locked(folio));
	folio_put(folio);
	fput(file);
}
#endif

static int filemap_test_worker(void *data)
{
	struct filemap_test_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < FILEMAP_TEST_ITERATIONS; iteration++) {
		pgoff_t index = FILEMAP_TEST_INDEX_BASE +
				worker->id * FILEMAP_TEST_ITERATIONS + iteration;
		struct folio *folio = folio_alloc(GFP_KERNEL, 0);
		struct folio *found;
		int ret;

		if (!folio) {
			atomic_inc(&worker->errors);
			continue;
		}
		ret = filemap_add_folio(worker->mapping, folio, index,
					GFP_KERNEL);
		if (ret) {
			atomic_inc(&worker->errors);
			folio_put(folio);
			continue;
		}
		folio_unlock(folio);

		found = filemap_get_folio(worker->mapping, index);
		if (found != folio)
			atomic_inc(&worker->errors);
		if (!IS_ERR_OR_NULL(found))
			folio_put(found);

		folio_lock(folio);
		filemap_remove_folio(folio);
		folio_put(folio);
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void filemap_test_concurrent(struct kunit *test)
{
	struct filemap_test_worker workers[FILEMAP_TEST_WORKERS] = {};
	struct task_struct *tasks[FILEMAP_TEST_WORKERS] = {};
	struct address_space *mapping;
	struct file *file;
	unsigned int index;
	bool timed_out = false;

	file = filemap_test_file(test);
	mapping = file->f_mapping;
	for (index = 0; index < FILEMAP_TEST_WORKERS; index++) {
		workers[index].mapping = mapping;
		workers[index].id = index;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(filemap_test_worker, &workers[index],
					   "filemap-page-cache-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < FILEMAP_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 FILEMAP_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < FILEMAP_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	KUNIT_EXPECT_EQ(test, 0L, mapping->nrpages);
	fput(file);
}

static struct kunit_case filemap_page_cache_test_cases[] = {
#ifdef CONFIG_RUST_FILEMAP_PAGE_CACHE
	KUNIT_CASE(filemap_test_failure_store),
	KUNIT_CASE(filemap_test_failure_add_rollback),
#endif
	KUNIT_CASE(filemap_test_order_zero_roundtrip),
	KUNIT_CASE(filemap_test_direct_insert),
	KUNIT_CASE(filemap_test_duplicate_rollback),
	KUNIT_CASE(filemap_test_lookup_existing),
	KUNIT_CASE(filemap_test_missing_lookup),
	KUNIT_CASE(filemap_test_create_lookup),
	KUNIT_CASE(filemap_test_nowait_lock),
	KUNIT_CASE(filemap_test_for_mmap_unlocks),
	KUNIT_CASE(filemap_test_order_fallback),
	KUNIT_CASE(filemap_test_large_folio),
	KUNIT_CASE(filemap_test_dontcache_lookup),
	KUNIT_CASE(filemap_test_concurrent),
	{}
};

static struct kunit_suite filemap_page_cache_test_suite = {
	.name = "filemap_page_cache",
	.test_cases = filemap_page_cache_test_cases,
};

kunit_test_suite(filemap_page_cache_test_suite);

MODULE_DESCRIPTION("KUnit tests for page-cache policy");
MODULE_LICENSE("GPL");
