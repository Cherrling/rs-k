// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/folio-migration-rust.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/mm_inline.h>
#include <linux/migrate.h>
#include <linux/page-flags.h>
#include <linux/sched.h>
#include <linux/sched/task.h>
#include <linux/string.h>
#include <linux/uaccess.h>

#define FOLIO_MIGRATION_TEST_TIMEOUT (5 * HZ)
#define FOLIO_MIGRATION_TEST_WORKERS 4
#define FOLIO_MIGRATION_TEST_PATTERN 0x5a
#define FOLIO_MIGRATION_TEST_BYTES 64

struct folio_migration_test_alloc {
	unsigned int allocations;
	unsigned int releases;
	bool fail;
};

struct folio_migration_test_fixture {
	unsigned long address;
	unsigned long pfn;
};

struct folio_migration_test_worker {
	struct mm_struct *mm;
	struct list_head pages;
	struct folio_migration_test_alloc alloc;
	unsigned int succeeded;
	int rc;
	struct completion done;
};

static struct folio *folio_migration_test_alloc_target(struct folio *src,
						       unsigned long private)
{
	struct folio_migration_test_alloc *alloc =
		(struct folio_migration_test_alloc *)private;
	struct page *page;

	if (alloc->fail)
		return NULL;

	page = alloc_pages(GFP_HIGHUSER_MOVABLE | __GFP_COMP, 0);
	if (!page)
		return NULL;

	alloc->allocations++;
	return page_folio(page);
}

static void folio_migration_test_put_target(struct folio *folio,
					    unsigned long private)
{
	struct folio_migration_test_alloc *alloc =
		(struct folio_migration_test_alloc *)private;

	alloc->releases++;
	folio_put(folio);
}

static unsigned long folio_migration_test_map(struct kunit *test)
{
	unsigned long address;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	address = vm_mmap(NULL, 0, PAGE_SIZE, PROT_READ | PROT_WRITE,
			  MAP_PRIVATE | MAP_ANONYMOUS, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(address));
#ifdef CONFIG_TRANSPARENT_HUGEPAGE
	KUNIT_ASSERT_EQ(test, 0,
			do_madvise(current->mm, address, PAGE_SIZE,
				   MADV_NOHUGEPAGE));
#endif
	return address;
}

static void folio_migration_test_fault(struct kunit *test,
				       unsigned long address)
{
	unsigned int attempt;

	for (attempt = 0; attempt < 4; attempt++) {
		struct vm_area_struct *vma;
		vm_fault_t ret;

		mmap_read_lock(current->mm);
		vma = find_vma(current->mm, address);
		KUNIT_ASSERT_NOT_NULL(test, vma);
		ret = handle_mm_fault(vma, address,
				      FAULT_FLAG_DEFAULT | FAULT_FLAG_USER |
					      FAULT_FLAG_WRITE,
				      NULL);
		if (ret & VM_FAULT_RETRY)
			continue;
		if (!(ret & VM_FAULT_COMPLETED))
			mmap_read_unlock(current->mm);
		KUNIT_ASSERT_EQ(test, 0, ret & VM_FAULT_ERROR);
		return;
	}

	KUNIT_FAIL(test, "anonymous migration fixture kept retrying");
}

static void folio_migration_test_fill(struct kunit *test, unsigned long address)
{
	u8 pattern[FOLIO_MIGRATION_TEST_BYTES];

	memset(pattern, FOLIO_MIGRATION_TEST_PATTERN, sizeof(pattern));
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user((void __user *)address, pattern,
				     sizeof(pattern)));
}

static void folio_migration_test_verify(struct kunit *test,
					unsigned long address)
{
	u8 expected[FOLIO_MIGRATION_TEST_BYTES];
	u8 actual[FOLIO_MIGRATION_TEST_BYTES];

	memset(expected, FOLIO_MIGRATION_TEST_PATTERN, sizeof(expected));
	memset(actual, 0, sizeof(actual));
	KUNIT_ASSERT_EQ(test, 0,
			copy_from_user(actual, (void __user *)address,
				       sizeof(actual)));
	KUNIT_EXPECT_MEMEQ(test, actual, expected, sizeof(actual));
}

static struct folio *folio_migration_test_folio(struct kunit *test,
						unsigned long address)
{
	struct folio *folio = NULL;
	spinlock_t *ptl; /* protects @ptep. */
	pmd_t *pmd;
	pte_t *ptep;

	mmap_read_lock(current->mm);
	pmd = pmd_offset(pud_offset(p4d_offset(pgd_offset(current->mm, address),
					       address),
				    address),
			 address);
	ptep = pte_offset_map_lock(current->mm, pmd, address, &ptl);
	if (ptep) {
		struct vm_area_struct *vma = find_vma(current->mm, address);
		struct page *page;

		KUNIT_ASSERT_NOT_NULL(test, vma);
		page = vm_normal_page(vma, address, ptep_get(ptep));
		if (page) {
			folio = page_folio(page);
			folio_get(folio);
		}
		pte_unmap_unlock(ptep, ptl);
	}
	mmap_read_unlock(current->mm);
	KUNIT_ASSERT_NOT_NULL(test, folio);
	return folio;
}

static struct folio_migration_test_fixture
folio_mig_isolate(struct kunit *test, struct list_head *pages)
{
	struct folio_migration_test_fixture fixture;
	struct folio *folio;
	bool isolated;

	INIT_LIST_HEAD(pages);
	fixture.address = folio_migration_test_map(test);
	folio_migration_test_fault(test, fixture.address);
	folio_migration_test_fill(test, fixture.address);
	lru_add_drain_all();

	folio = folio_migration_test_folio(test, fixture.address);
	fixture.pfn = page_to_pfn(&folio->page);
	isolated = isolate_folio_to_list(folio, pages);
	folio_put(folio);
	KUNIT_ASSERT_TRUE(test, isolated);
	KUNIT_ASSERT_FALSE(test, list_empty(pages));
	return fixture;
}

static void folio_migration_test_cleanup(struct list_head *pages,
					 unsigned long address)
{
	if (!list_empty(pages))
		putback_movable_pages(pages);
	if (address)
		vm_munmap(address, PAGE_SIZE);
}

#ifdef CONFIG_RUST_FOLIO_MIGRATION
static void folio_migration_test_reset(void)
{
	rust_folio_mig_reset();
}

static void folio_mig_expect_stage(struct kunit *test, unsigned int stage,
				   int expected)
{
	KUNIT_EXPECT_EQ(test, expected, rust_folio_mig_stage_count(stage));
}
#endif

static void folio_migration_test_empty(struct kunit *test)
{
	struct folio_migration_test_alloc alloc = {};
	struct list_head pages;
	unsigned int succeeded = UINT_MAX;
	int rc;

	INIT_LIST_HEAD(&pages);
	rc = migrate_pages(&pages, folio_migration_test_alloc_target,
			   folio_migration_test_put_target,
			   (unsigned long)&alloc, MIGRATE_ASYNC, MR_COMPACTION,
			   &succeeded);
	KUNIT_EXPECT_EQ(test, 0, rc);
	KUNIT_EXPECT_EQ(test, 0, succeeded);
	KUNIT_EXPECT_EQ(test, 0, alloc.allocations);
	KUNIT_EXPECT_EQ(test, 0, alloc.releases);
}

static void folio_migration_test_sync_success(struct kunit *test)
{
	struct folio_migration_test_alloc alloc = {};
	struct folio_migration_test_fixture fixture;
	struct folio *new_folio;
	struct list_head pages;
	unsigned int succeeded = 0;
	int rc;

	fixture = folio_mig_isolate(test, &pages);
#ifdef CONFIG_RUST_FOLIO_MIGRATION
	folio_migration_test_reset();
#endif
	rc = migrate_pages(&pages, folio_migration_test_alloc_target,
			   folio_migration_test_put_target,
			   (unsigned long)&alloc, MIGRATE_SYNC, MR_SYSCALL,
			   &succeeded);
#ifdef CONFIG_RUST_FOLIO_MIGRATION
	folio_mig_expect_stage(test, RUST_FOLIO_MIG_UNMAP_SRC_LOCK, 1);
	folio_mig_expect_stage(test, RUST_FOLIO_MIG_UNMAP_DST_LOCK, 1);
	folio_mig_expect_stage(test, RUST_FOLIO_MIG_UNMAP_ANON_VMA, 1);
	folio_mig_expect_stage(test, RUST_FOLIO_MIG_UNMAP_MAPPED, 1);
	folio_mig_expect_stage(test, RUST_FOLIO_MIG_UNDO_SRC, 0);
	folio_mig_expect_stage(test, RUST_FOLIO_MIG_UNDO_DST, 0);
#endif
	KUNIT_EXPECT_EQ(test, 0, rc);
	KUNIT_EXPECT_EQ(test, 1, succeeded);
	KUNIT_EXPECT_EQ(test, 1, alloc.allocations);
	KUNIT_EXPECT_EQ(test, 0, alloc.releases);
	KUNIT_EXPECT_TRUE(test, list_empty(&pages));

	folio_migration_test_verify(test, fixture.address);
	new_folio = folio_migration_test_folio(test, fixture.address);
	KUNIT_EXPECT_NE(test, fixture.pfn, page_to_pfn(&new_folio->page));
	folio_put(new_folio);

	folio_migration_test_cleanup(&pages, fixture.address);
}

static void folio_migration_test_async_success(struct kunit *test)
{
	struct folio_migration_test_alloc alloc = {};
	struct folio_migration_test_fixture fixture;
	struct list_head pages;
	unsigned int succeeded = 0;
	int rc;

	fixture = folio_mig_isolate(test, &pages);
	rc = migrate_pages(&pages, folio_migration_test_alloc_target,
			   folio_migration_test_put_target,
			   (unsigned long)&alloc, MIGRATE_ASYNC, MR_COMPACTION,
			   &succeeded);
	KUNIT_EXPECT_EQ(test, 0, rc);
	KUNIT_EXPECT_EQ(test, 1, succeeded);
	KUNIT_EXPECT_EQ(test, 1, alloc.allocations);
	KUNIT_EXPECT_TRUE(test, list_empty(&pages));
	folio_migration_test_verify(test, fixture.address);

	folio_migration_test_cleanup(&pages, fixture.address);
}

#ifdef CONFIG_RUST_FOLIO_MIGRATION
static void folio_migration_test_retry(struct kunit *test)
{
	struct folio_migration_test_alloc alloc = {};
	struct folio_migration_test_fixture fixture;
	struct list_head pages;
	unsigned int succeeded = 0;
	int rc;

	fixture = folio_mig_isolate(test, &pages);
	folio_migration_test_reset();
	rust_helper_folio_mig_fail_next(RUST_FOLIO_MIG_UNMAP_SRC_LOCK);

	rc = migrate_pages(&pages, folio_migration_test_alloc_target,
			   folio_migration_test_put_target,
			   (unsigned long)&alloc, MIGRATE_ASYNC, MR_COMPACTION,
			   &succeeded);
	KUNIT_EXPECT_EQ(test, 0, rc);
	KUNIT_EXPECT_EQ(test, 1, succeeded);
	KUNIT_EXPECT_EQ(test, 2, alloc.allocations);
	KUNIT_EXPECT_EQ(test, 1, alloc.releases);
	KUNIT_EXPECT_EQ(test, 1, rust_folio_mig_failure_count());
	KUNIT_EXPECT_TRUE(test, list_empty(&pages));
	folio_migration_test_verify(test, fixture.address);

	folio_migration_test_cleanup(&pages, fixture.address);
}

static void folio_migration_test_alloc_failure(struct kunit *test)
{
	struct folio_migration_test_alloc alloc = {};
	struct folio_migration_test_fixture fixture;
	struct list_head pages;
	unsigned int succeeded = UINT_MAX;
	int rc;

	fixture = folio_mig_isolate(test, &pages);
	folio_migration_test_reset();
	rust_helper_folio_mig_fail_next(RUST_FOLIO_MIG_UNMAP_ALLOC);

	rc = migrate_pages(&pages, folio_migration_test_alloc_target,
			   folio_migration_test_put_target,
			   (unsigned long)&alloc, MIGRATE_ASYNC, MR_COMPACTION,
			   &succeeded);
	KUNIT_EXPECT_EQ(test, -ENOMEM, rc);
	KUNIT_EXPECT_EQ(test, 0, succeeded);
	KUNIT_EXPECT_EQ(test, 0, alloc.allocations);
	KUNIT_EXPECT_EQ(test, 1, rust_folio_mig_failure_count());
	KUNIT_EXPECT_FALSE(test, list_empty(&pages));
	folio_migration_test_verify(test, fixture.address);

	folio_migration_test_cleanup(&pages, fixture.address);
}

static void folio_migration_test_move_failure(struct kunit *test)
{
	struct folio_migration_test_alloc alloc = {};
	struct folio_migration_test_fixture fixture;
	struct list_head pages;
	unsigned int succeeded = UINT_MAX;
	int rc;

	fixture = folio_mig_isolate(test, &pages);
	folio_migration_test_reset();
	rust_helper_folio_mig_fail_next(RUST_FOLIO_MIG_MOVE_MAPPING);

	rc = migrate_pages(&pages, folio_migration_test_alloc_target,
			   folio_migration_test_put_target,
			   (unsigned long)&alloc, MIGRATE_ASYNC, MR_COMPACTION,
			   &succeeded);
	KUNIT_EXPECT_EQ(test, 1, rc);
	KUNIT_EXPECT_EQ(test, 0, succeeded);
	KUNIT_EXPECT_EQ(test, 1, alloc.allocations);
	KUNIT_EXPECT_EQ(test, 1, alloc.releases);
	KUNIT_EXPECT_EQ(test, 1, rust_folio_mig_failure_count());
	KUNIT_EXPECT_FALSE(test, list_empty(&pages));
	folio_migration_test_verify(test, fixture.address);

	folio_migration_test_cleanup(&pages, fixture.address);
}
#endif

static int folio_migration_test_worker(void *data)
{
	struct folio_migration_test_worker *worker = data;

	kthread_use_mm(worker->mm);
	worker->rc = migrate_pages(&worker->pages,
				   folio_migration_test_alloc_target,
				   folio_migration_test_put_target,
				   (unsigned long)&worker->alloc, MIGRATE_SYNC,
				   MR_SYSCALL, &worker->succeeded);
	if (!list_empty(&worker->pages))
		putback_movable_pages(&worker->pages);
	kthread_unuse_mm(worker->mm);
	mmput(worker->mm);

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void folio_migration_test_concurrent(struct kunit *test)
{
	struct folio_migration_test_fixture
		fixtures[FOLIO_MIGRATION_TEST_WORKERS];
	struct folio_migration_test_worker
		workers[FOLIO_MIGRATION_TEST_WORKERS] = {};
	struct task_struct *tasks[FOLIO_MIGRATION_TEST_WORKERS] = {};
	bool timed_out = false;
	unsigned int index;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	for (index = 0; index < FOLIO_MIGRATION_TEST_WORKERS; index++)
		fixtures[index] =
			folio_mig_isolate(test, &workers[index].pages);

	for (index = 0; index < FOLIO_MIGRATION_TEST_WORKERS; index++) {
		workers[index].mm = current->mm;
		init_completion(&workers[index].done);
		mmget(workers[index].mm);
		tasks[index] = kthread_run(folio_migration_test_worker,
					   &workers[index],
					   "folio-migration-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < FOLIO_MIGRATION_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 FOLIO_MIGRATION_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < FOLIO_MIGRATION_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, workers[index].rc);
		KUNIT_EXPECT_EQ(test, 1, workers[index].succeeded);
		KUNIT_EXPECT_TRUE(test, list_empty(&workers[index].pages));
		folio_migration_test_verify(test, fixtures[index].address);
		KUNIT_EXPECT_EQ(test, 0,
				vm_munmap(fixtures[index].address, PAGE_SIZE));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case folio_migration_test_cases[] = {
	KUNIT_CASE(folio_migration_test_empty),
	KUNIT_CASE(folio_migration_test_sync_success),
	KUNIT_CASE(folio_migration_test_async_success),
#ifdef CONFIG_RUST_FOLIO_MIGRATION
	KUNIT_CASE(folio_migration_test_retry),
	KUNIT_CASE(folio_migration_test_alloc_failure),
	KUNIT_CASE(folio_migration_test_move_failure),
#endif
	KUNIT_CASE(folio_migration_test_concurrent),
	{}
};

static struct kunit_suite folio_migration_test_suite = {
	.name = "folio_migration",
	.test_cases = folio_migration_test_cases,
};

kunit_test_suite(folio_migration_test_suite);

MODULE_DESCRIPTION("KUnit tests for folio migration");
MODULE_LICENSE("GPL");
