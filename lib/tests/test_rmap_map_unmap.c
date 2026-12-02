// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/file.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/pagemap.h>
#include <linux/rmap.h>
#include <linux/rmap-rust.h>
#include <linux/sched.h>
#include <linux/shmem_fs.h>

#define RMAP_TEST_TIMEOUT		(5 * HZ)
#define RMAP_TEST_WORKERS		4
#define RMAP_TEST_ITERATIONS		32

struct rmap_test_worker {
	struct completion done;
	struct mm_struct *mm;
	unsigned long address;
	atomic_t errors;
};

static unsigned long rmap_test_map(struct kunit *test, struct file *file,
				   unsigned long length, unsigned long flags)
{
	unsigned long address;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	address = vm_mmap(file, 0, length, PROT_READ | PROT_WRITE, flags, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(address));
	return address;
}

static unsigned long rmap_test_fault(struct kunit *test,
				     unsigned long address)
{
	struct mm_struct *mm = current->mm;
	struct vm_area_struct *vma;
	vm_fault_t ret;

	KUNIT_ASSERT_NOT_NULL(test, mm);
	mmap_read_lock(mm);
	vma = find_vma(mm, address);
	if (!vma || address < vma->vm_start || address >= vma->vm_end) {
		mmap_read_unlock(mm);
		KUNIT_FAIL(test, "fault address is not covered by one VMA");
		return 0;
	}

	ret = handle_mm_fault(vma, address,
			      FAULT_FLAG_DEFAULT | FAULT_FLAG_WRITE |
			      FAULT_FLAG_USER, NULL);
	if (ret & VM_FAULT_RETRY) {
		mmap_read_unlock(mm);
		KUNIT_FAIL(test, "fault unexpectedly requested a retry");
		return 0;
	}
	if (!(ret & VM_FAULT_COMPLETED))
		mmap_read_unlock(mm);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	return address;
}

/*
 * Returns with the mmap write lock held. The caller must release the lock.
 */
static struct vm_area_struct *
rmap_test_lock_vma(struct kunit *test, unsigned long address,
		   unsigned long length)
{
	struct mm_struct *mm = current->mm;
	struct vm_area_struct *vma;

	if (!mm) {
		KUNIT_FAIL(test, "no current mm");
		return NULL;
	}
	mmap_write_lock(mm);
	vma = find_vma(mm, address);
	if (!vma || address < vma->vm_start || address + length > vma->vm_end) {
		mmap_write_unlock(mm);
		KUNIT_FAIL(test, "mapping is not covered by one VMA");
		return NULL;
	}
	return vma;
}

static void rmap_test_unmap(unsigned long address, unsigned long length)
{
	if (address)
		vm_munmap(address, length);
}

#ifdef CONFIG_RUST_RMAP_MAP_UNMAP
static unsigned int rmap_test_count(unsigned int stage)
{
	return rust_rmap_map_unmap_test_count(stage);
}

static void rmap_test_reset(void)
{
	rust_rmap_map_unmap_test_reset();
}
#endif

static void rmap_test_anonymous_roundtrip(struct kunit *test)
{
	unsigned long address;
#ifdef CONFIG_RUST_RMAP_MAP_UNMAP
	unsigned int add_new;
	unsigned int remove_pte;

	rmap_test_reset();
	add_new = rmap_test_count(RUST_RMAP_TEST_FAIL_ADD_NEW);
	remove_pte = rmap_test_count(RUST_RMAP_TEST_FAIL_REMOVE_PTE);
#endif
	address = rmap_test_map(test, NULL, 2 * PAGE_SIZE,
				MAP_PRIVATE | MAP_ANONYMOUS);

	rmap_test_fault(test, address);
#ifdef CONFIG_RUST_RMAP_MAP_UNMAP
	KUNIT_EXPECT_GT(test,
			rmap_test_count(RUST_RMAP_TEST_FAIL_ADD_NEW), add_new);
#endif
	KUNIT_EXPECT_EQ(test, 0, vm_munmap(address, 2 * PAGE_SIZE));
#ifdef CONFIG_RUST_RMAP_MAP_UNMAP
	KUNIT_EXPECT_GT(test,
			rmap_test_count(RUST_RMAP_TEST_FAIL_REMOVE_PTE),
			remove_pte);
#endif
}

static void rmap_test_file_roundtrip(struct kunit *test)
{
	unsigned long address;
#ifdef CONFIG_RUST_RMAP_MAP_UNMAP
	unsigned int add_file;
	unsigned int remove_pte;
#endif
	struct file *file;

	file = shmem_file_setup("[rmap-map-unmap]", PAGE_SIZE,
				EMPTY_VMA_FLAGS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, file);
#ifdef CONFIG_RUST_RMAP_MAP_UNMAP
	rmap_test_reset();
	add_file = rmap_test_count(RUST_RMAP_TEST_FAIL_ADD_FILE);
	remove_pte = rmap_test_count(RUST_RMAP_TEST_FAIL_REMOVE_PTE);
#endif
	address = rmap_test_map(test, file, PAGE_SIZE, MAP_SHARED);

	rmap_test_fault(test, address);
#ifdef CONFIG_RUST_RMAP_MAP_UNMAP
	KUNIT_EXPECT_GT(test,
			rmap_test_count(RUST_RMAP_TEST_FAIL_ADD_FILE), add_file);
#endif
	KUNIT_EXPECT_EQ(test, 0, vm_munmap(address, PAGE_SIZE));
#ifdef CONFIG_RUST_RMAP_MAP_UNMAP
	KUNIT_EXPECT_GT(test,
			rmap_test_count(RUST_RMAP_TEST_FAIL_REMOVE_PTE),
			remove_pte);
#endif
	fput(file);
}

static void rmap_test_small_transitions(struct kunit *test)
{
	struct vm_area_struct *vma;
	struct folio *folio;
	unsigned long address;

	address = rmap_test_map(test, NULL, PAGE_SIZE,
				MAP_PRIVATE | MAP_ANONYMOUS);
	rmap_test_fault(test, address);

	folio = folio_alloc(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, folio);
	folio_lock(folio);
	vma = rmap_test_lock_vma(test, address, PAGE_SIZE);
	KUNIT_ASSERT_NOT_NULL(test, vma);

	folio_add_new_anon_rmap(folio, vma, address, RMAP_NONE);
	KUNIT_EXPECT_EQ(test, 1, folio_mapcount(folio));
	folio_add_anon_rmap_ptes(folio, &folio->page, 1, vma, address,
				 RMAP_NONE);
	KUNIT_EXPECT_EQ(test, 2, folio_mapcount(folio));
	folio_move_anon_rmap(folio, vma);
	folio_remove_rmap_ptes(folio, &folio->page, 1, vma);
	KUNIT_EXPECT_EQ(test, 1, folio_mapcount(folio));
	folio_remove_rmap_ptes(folio, &folio->page, 1, vma);
	KUNIT_EXPECT_EQ(test, 0, folio_mapcount(folio));

	mmap_write_unlock(current->mm);
	folio_unlock(folio);
	folio_put(folio);
	rmap_test_unmap(address, PAGE_SIZE);
}

static void rmap_test_large_partial(struct kunit *test)
{
	struct vm_area_struct *vma;
	struct folio *folio;
	unsigned long address;
	unsigned int pages;

	address = rmap_test_map(test, NULL, 4 * PAGE_SIZE,
				MAP_PRIVATE | MAP_ANONYMOUS);
	rmap_test_fault(test, address);

	folio = filemap_alloc_folio(GFP_KERNEL, 2, NULL);
	if (!folio) {
		rmap_test_unmap(address, 4 * PAGE_SIZE);
		kunit_skip(test, "order-2 folio allocation failed");
		return;
	}

	pages = folio_nr_pages(folio);
	KUNIT_ASSERT_EQ(test, 4, pages);
	folio_lock(folio);
	vma = rmap_test_lock_vma(test, address, 4 * PAGE_SIZE);
	KUNIT_ASSERT_NOT_NULL(test, vma);

	folio_add_new_anon_rmap(folio, vma, address, RMAP_NONE);
	KUNIT_EXPECT_EQ(test, pages, folio_mapcount(folio));
	folio_move_anon_rmap(folio, vma);
	folio_remove_rmap_ptes(folio, folio_page(folio, 0), 2, vma);
	KUNIT_EXPECT_EQ(test, 2, folio_mapcount(folio));
#ifdef CONFIG_TRANSPARENT_HUGEPAGE
	KUNIT_EXPECT_TRUE(test, folio_test_partially_mapped(folio));
#endif
	folio_remove_rmap_ptes(folio, folio_page(folio, 2), 2, vma);
	KUNIT_EXPECT_EQ(test, 0, folio_mapcount(folio));

	mmap_write_unlock(current->mm);
	folio_unlock(folio);
	folio_put(folio);
	rmap_test_unmap(address, 4 * PAGE_SIZE);
}

#ifdef CONFIG_TRANSPARENT_HUGEPAGE
static void rmap_test_pmd_transitions(struct kunit *test)
{
	struct vm_area_struct *vma;
	struct folio *file_folio;
	struct folio *folio;
	unsigned long address;

	address = rmap_test_map(test, NULL, HPAGE_PMD_SIZE,
				MAP_PRIVATE | MAP_ANONYMOUS);
	rmap_test_fault(test, address);

	folio = filemap_alloc_folio(GFP_KERNEL, HPAGE_PMD_ORDER, NULL);
	if (!folio) {
		rmap_test_unmap(address, HPAGE_PMD_SIZE);
		kunit_skip(test, "PMD-sized folio allocation failed");
		return;
	}

	KUNIT_ASSERT_EQ(test, HPAGE_PMD_NR, folio_nr_pages(folio));
	folio_lock(folio);
	vma = rmap_test_lock_vma(test, address, HPAGE_PMD_SIZE);
	KUNIT_ASSERT_NOT_NULL(test, vma);

	folio_add_new_anon_rmap(folio, vma, address, RMAP_NONE);
	KUNIT_EXPECT_EQ(test, 1, folio_mapcount(folio));
	folio_add_anon_rmap_pmd(folio, &folio->page, vma, address, RMAP_NONE);
	KUNIT_EXPECT_EQ(test, 2, folio_mapcount(folio));
	folio_remove_rmap_pmd(folio, &folio->page, vma);
	KUNIT_EXPECT_EQ(test, 1, folio_mapcount(folio));
	folio_remove_rmap_pmd(folio, &folio->page, vma);
	KUNIT_EXPECT_EQ(test, 0, folio_mapcount(folio));

	folio_unlock(folio);
	folio_put(folio);

	file_folio = filemap_alloc_folio(GFP_KERNEL, HPAGE_PMD_ORDER, NULL);
	if (file_folio) {
		folio_lock(file_folio);
		folio_add_file_rmap_pmd(file_folio, &file_folio->page, vma);
		KUNIT_EXPECT_EQ(test, 1, folio_mapcount(file_folio));
		folio_add_file_rmap_pmd(file_folio, &file_folio->page, vma);
		KUNIT_EXPECT_EQ(test, 2, folio_mapcount(file_folio));
		folio_remove_rmap_pmd(file_folio, &file_folio->page, vma);
		KUNIT_EXPECT_EQ(test, 1, folio_mapcount(file_folio));
		folio_remove_rmap_pmd(file_folio, &file_folio->page, vma);
		KUNIT_EXPECT_EQ(test, 0, folio_mapcount(file_folio));
		folio_unlock(file_folio);
		folio_put(file_folio);
	} else {
		kunit_warn(test, "second PMD-sized folio allocation failed");
	}

	mmap_write_unlock(current->mm);
	rmap_test_unmap(address, HPAGE_PMD_SIZE);
}
#endif

static int rmap_test_fault_worker(void *data)
{
	struct rmap_test_worker *worker = data;
	unsigned int iteration;

	kthread_use_mm(worker->mm);
	for (iteration = 0; iteration < RMAP_TEST_ITERATIONS; iteration++) {
		struct vm_area_struct *vma;
		vm_fault_t ret;
		unsigned int attempt;

		for (attempt = 0; attempt < 4; attempt++) {
			mmap_read_lock(worker->mm);
			vma = find_vma(worker->mm, worker->address);
			if (!vma || worker->address < vma->vm_start ||
			    worker->address >= vma->vm_end) {
				atomic_inc(&worker->errors);
				mmap_read_unlock(worker->mm);
				goto out;
			}
			ret = handle_mm_fault(vma, worker->address,
					      FAULT_FLAG_DEFAULT |
					      FAULT_FLAG_WRITE |
					      FAULT_FLAG_USER, NULL);
			if (ret & VM_FAULT_RETRY)
				continue;
			if (!(ret & VM_FAULT_COMPLETED))
				mmap_read_unlock(worker->mm);
			if (ret & VM_FAULT_ERROR)
				atomic_inc(&worker->errors);
			break;
		}
		if (attempt == 4)
			atomic_inc(&worker->errors);
		if (atomic_read(&worker->errors))
			break;
	}
out:
	kthread_unuse_mm(worker->mm);
	mmput(worker->mm);

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void rmap_test_concurrent_shared_file(struct kunit *test)
{
	struct rmap_test_worker workers[RMAP_TEST_WORKERS] = {};
	struct task_struct *tasks[RMAP_TEST_WORKERS] = {};
	unsigned long addresses[RMAP_TEST_WORKERS] = {};
	struct mm_struct *mm;
#ifdef CONFIG_RUST_RMAP_MAP_UNMAP
	unsigned int add_file;
#endif
	unsigned int index;
	bool timed_out = false;
	struct file *file;

	file = shmem_file_setup("[rmap-concurrent]", PAGE_SIZE,
				EMPTY_VMA_FLAGS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, file);
#ifdef CONFIG_RUST_RMAP_MAP_UNMAP
	rmap_test_reset();
	add_file = rmap_test_count(RUST_RMAP_TEST_FAIL_ADD_FILE);
#endif
	for (index = 0; index < RMAP_TEST_WORKERS; index++) {
		addresses[index] = rmap_test_map(test, file, PAGE_SIZE,
						 MAP_SHARED);
	}
	mm = current->mm;

	for (index = 0; index < RMAP_TEST_WORKERS; index++) {
		workers[index].mm = mm;
		workers[index].address = addresses[index];
		atomic_set(&workers[index].errors, 0);
		init_completion(&workers[index].done);
		mmget(mm);
		tasks[index] = kthread_run(rmap_test_fault_worker,
					   &workers[index],
					   "rmap-map-unmap-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < RMAP_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 RMAP_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < RMAP_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
		KUNIT_EXPECT_EQ(test, 0,
				vm_munmap(addresses[index], PAGE_SIZE));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
#ifdef CONFIG_RUST_RMAP_MAP_UNMAP
	KUNIT_EXPECT_GE(test,
			rmap_test_count(RUST_RMAP_TEST_FAIL_ADD_FILE),
			add_file + RMAP_TEST_WORKERS);
#endif
	fput(file);
}

#ifdef CONFIG_RUST_RMAP_MAP_UNMAP
static void rmap_test_injected_failures(struct kunit *test)
{
	unsigned int failures = 0;

	rmap_test_reset();

#define RMAP_TEST_FAIL(stage, expression) do {					\
	const unsigned int rmap_stage = (stage);				\
	unsigned int before = rmap_test_count(rmap_stage);			\
										\
	rust_helper_rmap_test_fail_next(rmap_stage);				\
	expression;								\
	failures++;								\
	KUNIT_EXPECT_EQ(test, before + 1, rmap_test_count(rmap_stage));		\
} while (0)

	RMAP_TEST_FAIL(RUST_RMAP_TEST_FAIL_ADD_ANON,
		       folio_add_anon_rmap_ptes(NULL, NULL, 1, NULL, 0,
						RMAP_NONE));
	RMAP_TEST_FAIL(RUST_RMAP_TEST_FAIL_ADD_NEW,
		       folio_add_new_anon_rmap(NULL, NULL, 0, RMAP_NONE));
	RMAP_TEST_FAIL(RUST_RMAP_TEST_FAIL_ADD_FILE,
		       folio_add_file_rmap_ptes(NULL, NULL, 1, NULL));
	RMAP_TEST_FAIL(RUST_RMAP_TEST_FAIL_REMOVE_PTE,
		       folio_remove_rmap_ptes(NULL, NULL, 1, NULL));
	RMAP_TEST_FAIL(RUST_RMAP_TEST_FAIL_MOVE,
		       folio_move_anon_rmap(NULL, NULL));
#ifdef CONFIG_TRANSPARENT_HUGEPAGE
	RMAP_TEST_FAIL(RUST_RMAP_TEST_FAIL_ADD_ANON,
		       folio_add_anon_rmap_pmd(NULL, NULL, NULL, 0, RMAP_NONE));
	RMAP_TEST_FAIL(RUST_RMAP_TEST_FAIL_ADD_FILE,
		       folio_add_file_rmap_pmd(NULL, NULL, NULL));
	RMAP_TEST_FAIL(RUST_RMAP_TEST_FAIL_REMOVE_PMD,
		       folio_remove_rmap_pmd(NULL, NULL, NULL));
#ifdef CONFIG_HAVE_ARCH_TRANSPARENT_HUGEPAGE_PUD
	RMAP_TEST_FAIL(RUST_RMAP_TEST_FAIL_ADD_FILE,
		       folio_add_file_rmap_pud(NULL, NULL, NULL));
	RMAP_TEST_FAIL(RUST_RMAP_TEST_FAIL_REMOVE_PUD,
		       folio_remove_rmap_pud(NULL, NULL, NULL));
#endif
#endif
#undef RMAP_TEST_FAIL

	KUNIT_EXPECT_EQ(test, failures,
			rust_rmap_map_unmap_test_failure_count());
}
#endif

static struct kunit_case rmap_map_unmap_test_cases[] = {
	KUNIT_CASE(rmap_test_anonymous_roundtrip),
	KUNIT_CASE(rmap_test_file_roundtrip),
	KUNIT_CASE(rmap_test_small_transitions),
	KUNIT_CASE(rmap_test_large_partial),
#ifdef CONFIG_TRANSPARENT_HUGEPAGE
	KUNIT_CASE(rmap_test_pmd_transitions),
#endif
	KUNIT_CASE(rmap_test_concurrent_shared_file),
#ifdef CONFIG_RUST_RMAP_MAP_UNMAP
	KUNIT_CASE(rmap_test_injected_failures),
#endif
	{}
};

static struct kunit_suite rmap_map_unmap_test_suite = {
	.name = "rmap_map_unmap",
	.test_cases = rmap_map_unmap_test_cases,
};

kunit_test_suite(rmap_map_unmap_test_suite);

MODULE_DESCRIPTION("KUnit tests for reverse-map insertion and removal");
MODULE_LICENSE("GPL");
