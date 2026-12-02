// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/mm_inline.h>
#include <linux/mmzone.h>
#include <linux/reclaim-folio-scan-rust.h>
#include <linux/sched.h>
#include <linux/sched/task.h>

#define RECLAIM_SCAN_TEST_TIMEOUT (5 * HZ)
#define RECLAIM_SCAN_TEST_WORKERS 4
#define RECLAIM_SCAN_TEST_LOOPS 500

struct reclaim_scan_test_worker {
	struct folio *folio;
	atomic_t errors;
	struct completion done;
};

static struct folio *reclaim_scan_test_alloc_folio(struct kunit *test,
						    unsigned int order)
{
	struct page *page;
	struct folio *folio;

	page = alloc_pages(GFP_KERNEL | __GFP_MOVABLE | __GFP_COMP, order);
	KUNIT_ASSERT_NOT_NULL(test, page);
	folio = page_folio(page);
	folio_get(folio);
	folio_add_lru(folio);
	lru_add_drain_all();
	KUNIT_ASSERT_TRUE(test, folio_test_lru(folio));
	return folio;
}

static void reclaim_scan_test_put_folio(struct kunit *test,
					struct folio *folio,
					struct list_head *isolated)
{
	if (!list_empty(isolated)) {
		KUNIT_ASSERT_PTR_EQ(test, folio, lru_to_folio(isolated));
		list_del_init(&folio->lru);
	} else {
		KUNIT_ASSERT_TRUE(test, folio_test_lru(folio));
		KUNIT_ASSERT_TRUE(test,
				  rust_reclaim_folio_scan_test_isolate_one(folio));
	}

	folio_put(folio);
	folio_put(folio);
	folio_put(folio);
}

static unsigned long reclaim_scan_test_isolate(struct folio *folio,
					       unsigned long nr_to_scan,
					       bool may_unmap,
					       int reclaim_idx,
					       struct list_head *isolated,
					       unsigned long *scanned)
{
	return rust_reclaim_scan_test_isolate(folio, nr_to_scan,
			may_unmap, reclaim_idx, isolated, scanned);
}

static void reclaim_scan_test_reset(void)
{
#ifdef CONFIG_RUST_RECLAIM_FOLIO_SCAN
	rust_reclaim_folio_scan_test_reset();
#endif
}

static void reclaim_scan_test_single_folio(struct kunit *test)
{
	struct list_head isolated;
	unsigned long scanned;
	unsigned long taken;
	struct folio *folio;

	folio = reclaim_scan_test_alloc_folio(test, 0);
	INIT_LIST_HEAD(&isolated);
	reclaim_scan_test_reset();

	taken = reclaim_scan_test_isolate(folio, 1, true,
					 MAX_NR_ZONES - 1, &isolated,
					 &scanned);
	KUNIT_EXPECT_EQ(test, 1, taken);
	KUNIT_EXPECT_EQ(test, 1, scanned);
	KUNIT_EXPECT_FALSE(test, folio_test_lru(folio));
	KUNIT_EXPECT_PTR_EQ(test, folio, lru_to_folio(&isolated));
#ifdef CONFIG_RUST_RECLAIM_FOLIO_SCAN
	KUNIT_EXPECT_EQ(test, 1,
			rust_reclaim_scan_test_count(RUST_RECLAIM_SCAN_TEST_TAKEN));
	KUNIT_EXPECT_EQ(test, 1,
			rust_reclaim_scan_test_count(RUST_RECLAIM_SCAN_TEST_TRACE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_reclaim_scan_test_count(RUST_RECLAIM_SCAN_TEST_UPDATE));
#endif

	reclaim_scan_test_put_folio(test, folio, &isolated);
}

static void reclaim_scan_test_scan_budget(struct kunit *test)
{
	struct list_head isolated;
	unsigned long scanned;
	unsigned long taken;
	struct folio *folio;
	unsigned long pages;

	folio = reclaim_scan_test_alloc_folio(test, 1);
	pages = folio_nr_pages(folio);
	KUNIT_ASSERT_EQ(test, 2, pages);
	INIT_LIST_HEAD(&isolated);

	taken = reclaim_scan_test_isolate(folio, 1, true,
					 MAX_NR_ZONES - 1, &isolated,
					 &scanned);
	KUNIT_EXPECT_EQ(test, pages, taken);
	KUNIT_EXPECT_EQ(test, pages, scanned);
	KUNIT_EXPECT_FALSE(test, folio_test_lru(folio));
	KUNIT_EXPECT_PTR_EQ(test, folio, lru_to_folio(&isolated));

	reclaim_scan_test_put_folio(test, folio, &isolated);
}

static void reclaim_scan_test_zone_skip(struct kunit *test)
{
	struct list_head isolated;
	unsigned long scanned;
	unsigned long taken;
	struct folio *folio;
	int zid;

	folio = reclaim_scan_test_alloc_folio(test, 0);
	zid = folio_zonenum(folio);
	if (zid == 0)
		kunit_skip(test, "the lowest zone cannot be filtered lower");

	INIT_LIST_HEAD(&isolated);
	reclaim_scan_test_reset();
	taken = reclaim_scan_test_isolate(folio, 1, true, zid - 1,
					 &isolated, &scanned);
	KUNIT_EXPECT_EQ(test, 0, taken);
	KUNIT_EXPECT_EQ(test, 1, scanned);
	KUNIT_EXPECT_TRUE(test, list_empty(&isolated));
	KUNIT_EXPECT_TRUE(test, folio_test_lru(folio));
#ifdef CONFIG_RUST_RECLAIM_FOLIO_SCAN
	KUNIT_EXPECT_EQ(test, 1,
			rust_reclaim_scan_test_count(RUST_RECLAIM_SCAN_TEST_ZONE_SKIP));
	KUNIT_EXPECT_EQ(test, 1,
			rust_reclaim_scan_test_count(RUST_RECLAIM_SCAN_TEST_RESPLICE));
#endif

	reclaim_scan_test_put_folio(test, folio, &isolated);
}

static unsigned long reclaim_scan_test_map(struct kunit *test)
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

static struct folio *reclaim_scan_test_map_folio(struct kunit *test,
						 unsigned long address)
{
	struct vm_area_struct *vma;
	struct folio *folio = NULL;
	spinlock_t *ptl;
	pmd_t *pmd;
	pte_t *ptep;
	vm_fault_t ret;

	mmap_read_lock(current->mm);
	vma = find_vma(current->mm, address);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	ret = handle_mm_fault(vma, address, FAULT_FLAG_WRITE, NULL);
	KUNIT_ASSERT_EQ(test, 0, ret & VM_FAULT_ERROR);
	if (ret & VM_FAULT_RETRY) {
		mmap_read_unlock(current->mm);
		KUNIT_FAIL(test, "mapped reclaim fixture retried");
		return NULL;
	}

	lru_add_drain_all();
	pmd = pmd_offset(pud_offset(p4d_offset(pgd_offset(current->mm,
							 address),
					       address), address), address);
	ptep = pte_offset_map_lock(current->mm, pmd, address, &ptl);
	if (ptep) {
		struct page *page = vm_normal_page(vma, address, ptep_get(ptep));

		if (page)
			folio = page_folio(page);
		pte_unmap_unlock(ptep, ptl);
	}
	mmap_read_unlock(current->mm);
	KUNIT_ASSERT_NOT_NULL(test, folio);
	KUNIT_ASSERT_TRUE(test, folio_mapped(folio));
	return folio;
}

static void reclaim_scan_test_mapped_skip(struct kunit *test)
{
	struct list_head isolated;
	unsigned long scanned;
	unsigned long taken;
	unsigned long address;
	struct folio *folio;

	address = reclaim_scan_test_map(test);
	folio = reclaim_scan_test_map_folio(test, address);
	lru_add_drain_all();
	INIT_LIST_HEAD(&isolated);
	reclaim_scan_test_reset();

	taken = reclaim_scan_test_isolate(folio, 1, false,
					 MAX_NR_ZONES - 1, &isolated,
					 &scanned);
	KUNIT_EXPECT_EQ(test, 0, taken);
	KUNIT_EXPECT_EQ(test, 1, scanned);
	KUNIT_EXPECT_TRUE(test, list_empty(&isolated));
	KUNIT_EXPECT_TRUE(test, folio_test_lru(folio));
#ifdef CONFIG_RUST_RECLAIM_FOLIO_SCAN
	KUNIT_EXPECT_EQ(test, 1,
			rust_reclaim_scan_test_count(RUST_RECLAIM_SCAN_TEST_MAPPED_SKIP));
#endif
	vm_munmap(address, PAGE_SIZE);
}

#ifdef CONFIG_RUST_RECLAIM_FOLIO_SCAN
static void reclaim_scan_test_failure_injection(struct kunit *test)
{
	static const struct {
		unsigned int stage;
		bool may_unmap;
		bool forced_zone;
	} cases[] = {
		{ RUST_RECLAIM_SCAN_TEST_ZONE_SKIP, true, true },
		{ RUST_RECLAIM_SCAN_TEST_LRU_SKIP, true, false },
		{ RUST_RECLAIM_SCAN_TEST_MAPPED_SKIP, false, false },
		{ RUST_RECLAIM_SCAN_TEST_TRY_GET, true, false },
		{ RUST_RECLAIM_SCAN_TEST_CLEAR_LRU, true, false },
	};
	struct folio *folio;
	unsigned int index;

	folio = reclaim_scan_test_alloc_folio(test, 0);
	for (index = 0; index < ARRAY_SIZE(cases); index++) {
		struct list_head isolated;
		unsigned long scanned;
		unsigned long taken;
		int reclaim_idx = MAX_NR_ZONES - 1;

		INIT_LIST_HEAD(&isolated);
		reclaim_scan_test_reset();
		rust_helper_reclaim_scan_test_fail_next(cases[index].stage);
		if (cases[index].forced_zone)
			reclaim_idx = folio_zonenum(folio);
		taken = reclaim_scan_test_isolate(folio, 1,
						 cases[index].may_unmap,
						 reclaim_idx, &isolated,
						 &scanned);
		KUNIT_EXPECT_EQ_MSG(test, 0, taken, "stage %u",
				    cases[index].stage);
		KUNIT_EXPECT_EQ_MSG(test, 1, scanned, "stage %u",
				    cases[index].stage);
		KUNIT_EXPECT_TRUE(test, list_empty(&isolated));
		KUNIT_EXPECT_TRUE(test, folio_test_lru(folio));
		KUNIT_EXPECT_EQ_MSG(test, 1,
				    rust_reclaim_scan_test_failure_count(),
				    "stage %u", cases[index].stage);
		KUNIT_EXPECT_EQ_MSG(test, 1,
				    rust_reclaim_scan_test_count(cases[index].stage),
				    "stage %u", cases[index].stage);
	}
	{
		struct list_head isolated;

		INIT_LIST_HEAD(&isolated);
		reclaim_scan_test_put_folio(test, folio, &isolated);
	}
}
#endif

static void reclaim_scan_test_return_folios(struct list_head *list)
{
	while (!list_empty(list)) {
		struct folio *folio = lru_to_folio(list);

		list_del_init(&folio->lru);
		rust_reclaim_folio_scan_test_putback(folio);
	}
}

static int reclaim_scan_test_worker(void *data)
{
	struct reclaim_scan_test_worker *worker = data;
	unsigned int index;

	for (index = 0; index < RECLAIM_SCAN_TEST_LOOPS; index++) {
		struct list_head isolated;
		unsigned long scanned;
		unsigned long taken;

		INIT_LIST_HEAD(&isolated);
		taken = reclaim_scan_test_isolate(worker->folio, 1, true,
						 MAX_NR_ZONES - 1,
						 &isolated, &scanned);
		if ((taken == 0) != list_empty(&isolated))
			atomic_inc(&worker->errors);
		if (scanned > folio_nr_pages(worker->folio) &&
		    list_empty(&isolated))
			atomic_inc(&worker->errors);
		reclaim_scan_test_return_folios(&isolated);
		cond_resched();
	}
	complete(&worker->done);
	return 0;
}

static void reclaim_scan_test_concurrent(struct kunit *test)
{
	struct reclaim_scan_test_worker workers[RECLAIM_SCAN_TEST_WORKERS];
	struct task_struct *tasks[RECLAIM_SCAN_TEST_WORKERS];
	unsigned int index;
	bool timed_out = false;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		workers[index].folio = reclaim_scan_test_alloc_folio(test, 0);
		atomic_set(&workers[index].errors, 0);
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(reclaim_scan_test_worker,
					   &workers[index],
					   "reclaim-scan-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 RECLAIM_SCAN_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);

	lru_add_drain_all();
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		struct list_head isolated;

		INIT_LIST_HEAD(&isolated);
		reclaim_scan_test_put_folio(test, workers[index].folio,
					    &isolated);
	}
}

static struct kunit_case reclaim_scan_test_cases[] = {
	KUNIT_CASE(reclaim_scan_test_single_folio),
	KUNIT_CASE(reclaim_scan_test_scan_budget),
	KUNIT_CASE(reclaim_scan_test_zone_skip),
	KUNIT_CASE(reclaim_scan_test_mapped_skip),
#ifdef CONFIG_RUST_RECLAIM_FOLIO_SCAN
	KUNIT_CASE(reclaim_scan_test_failure_injection),
#endif
	KUNIT_CASE(reclaim_scan_test_concurrent),
	{}
};

static struct kunit_suite reclaim_scan_test_suite = {
	.name = "reclaim_folio_scan",
	.test_cases = reclaim_scan_test_cases,
};

kunit_test_suite(reclaim_scan_test_suite);
MODULE_DESCRIPTION("KUnit tests for reclaim LRU folio isolation");
MODULE_LICENSE("GPL");
