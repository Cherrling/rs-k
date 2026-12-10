// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/address-space-state-rust.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/file.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/pagemap.h>
#include <linux/pgtable.h>
#include <linux/sched.h>
#include <linux/shmem_fs.h>
#include <linux/uaccess.h>

#define ADDRESS_SPACE_TEST_WORKERS 4
#define ADDRESS_SPACE_TEST_ROUNDS 32
#define ADDRESS_SPACE_TEST_TIMEOUT (5 * HZ)
#define ADDRESS_SPACE_TEST_PAGES 8

struct address_space_test_worker {
	struct completion done;
	atomic_t errors;
	unsigned int index;
};

static struct file *address_space_test_file(struct kunit *test,
					    unsigned long pages)
{
	struct file *file;

	file = shmem_file_setup("[address-space-state]", pages * PAGE_SIZE,
				EMPTY_VMA_FLAGS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, file);
	return file;
}

static int address_space_test_fill(struct address_space *mapping,
				   unsigned int first, unsigned int pages)
{
	unsigned int index;

	for (index = first; index < first + pages; index++) {
		struct folio *folio;
		int ret;

		folio = folio_alloc(GFP_KERNEL, 0);
		if (!folio)
			return -ENOMEM;
		ret = filemap_add_folio(mapping, folio, index, GFP_KERNEL);
		if (ret) {
			folio_put(folio);
			truncate_inode_pages(mapping, 0);
			return ret;
		}
		folio_unlock(folio);
	}
	return 0;
}

static bool address_space_test_has_folio(struct address_space *mapping,
					 pgoff_t index)
{
	struct folio *folio;

	folio = filemap_get_folio(mapping, index);
	if (IS_ERR(folio))
		return false;
	folio_put(folio);
	return true;
}

static void address_space_test_expect_range(struct kunit *test,
					    struct address_space *mapping,
					    pgoff_t start, pgoff_t end,
					    bool present)
{
	pgoff_t index;

	for (index = start; index <= end; index++)
		KUNIT_EXPECT_EQ_MSG(test, present,
				    address_space_test_has_folio(mapping,
								 index),
				    "folio index %lu", index);
}

static void address_space_test_initialization_and_pages(struct kunit *test)
{
	struct address_space mapping = {};
	struct file *file;
	int ret;

	address_space_init_once(&mapping);
	KUNIT_EXPECT_TRUE(test, mapping_empty(&mapping));
	KUNIT_EXPECT_FALSE(test, mapping_mapped(&mapping));
	KUNIT_EXPECT_FALSE(test, mapping_exiting(&mapping));

	file = address_space_test_file(test, ADDRESS_SPACE_TEST_PAGES);
	ret = address_space_test_fill(file->f_mapping, 0, 6);
	KUNIT_ASSERT_EQ(test, 0, ret);

	truncate_inode_pages(file->f_mapping, 3 * PAGE_SIZE);
	address_space_test_expect_range(test, file->f_mapping, 0, 2, true);
	address_space_test_expect_range(test, file->f_mapping, 3, 5, false);

	truncate_inode_pages(file->f_mapping, 0);
	KUNIT_EXPECT_TRUE(test, mapping_empty(file->f_mapping));
	fput(file);
}

static void address_space_test_final_truncate(struct kunit *test)
{
	struct address_space *mapping;
	struct inode *inode;
	struct file *file;
	int ret;

	file = address_space_test_file(test, ADDRESS_SPACE_TEST_PAGES);
	mapping = file->f_mapping;
	inode = file_inode(file);
	ret = address_space_test_fill(mapping, 0, ADDRESS_SPACE_TEST_PAGES);
	KUNIT_ASSERT_EQ(test, 0, ret);

	inode_lock(inode);
	truncate_inode_pages_final(mapping);
	inode_unlock(inode);

	KUNIT_EXPECT_TRUE(test, mapping_exiting(mapping));
	KUNIT_EXPECT_TRUE(test, mapping_empty(mapping));
	address_space_test_expect_range(test, mapping, 0,
					ADDRESS_SPACE_TEST_PAGES - 1, false);
	fput(file);
}

static void address_space_test_invalidate_all(struct kunit *test)
{
	struct address_space *mapping;
	struct file *file;
	int ret;

	file = address_space_test_file(test, ADDRESS_SPACE_TEST_PAGES);
	mapping = file->f_mapping;
	ret = address_space_test_fill(mapping, 0, ADDRESS_SPACE_TEST_PAGES);
	KUNIT_ASSERT_EQ(test, 0, ret);

	KUNIT_EXPECT_EQ(test, 0, invalidate_inode_pages2(mapping));
	KUNIT_EXPECT_TRUE(test, mapping_empty(mapping));
	address_space_test_expect_range(test, mapping, 0,
					ADDRESS_SPACE_TEST_PAGES - 1, false);
	fput(file);
}

static void address_space_test_pagecache_and_size(struct kunit *test)
{
	struct address_space *mapping;
	struct inode *inode;
	struct file *file;
	int ret;

	file = address_space_test_file(test, ADDRESS_SPACE_TEST_PAGES);
	mapping = file->f_mapping;
	inode = file_inode(file);
	ret = address_space_test_fill(mapping, 0, ADDRESS_SPACE_TEST_PAGES);
	KUNIT_ASSERT_EQ(test, 0, ret);

	inode_lock(inode);
	truncate_setsize(inode, 3 * PAGE_SIZE);
	KUNIT_EXPECT_EQ(test, 3 * PAGE_SIZE, i_size_read(inode));
	address_space_test_expect_range(test, mapping, 0, 2, true);
	address_space_test_expect_range(test, mapping, 3,
					ADDRESS_SPACE_TEST_PAGES - 1, false);

	truncate_setsize(inode, 5 * PAGE_SIZE);
	KUNIT_EXPECT_EQ(test, 5 * PAGE_SIZE, i_size_read(inode));
	inode_unlock(inode);

	ret = address_space_test_fill(mapping, 3, 5);
	KUNIT_ASSERT_EQ(test, 0, ret);

	inode_lock(inode);
	i_size_write(inode, 2 * PAGE_SIZE);
	truncate_pagecache(inode, 2 * PAGE_SIZE);
	KUNIT_EXPECT_EQ(test, 2 * PAGE_SIZE, i_size_read(inode));
	address_space_test_expect_range(test, mapping, 0, 1, true);
	address_space_test_expect_range(test, mapping, 2,
					ADDRESS_SPACE_TEST_PAGES - 1, false);
	truncate_inode_pages(mapping, 0);
	inode_unlock(inode);
	fput(file);
}

static bool address_space_test_pte_present(unsigned long address)
{
	struct mm_struct *mm = current->mm;
	struct vm_area_struct *vma;
	bool present = false;
	/* Protects the page-table entry during the walk. */
	spinlock_t *ptl;
	pte_t *ptep;
	pgd_t *pgd;
	p4d_t *p4d;
	pud_t *pud;
	pmd_t *pmd;

	if (!mm)
		return false;

	mmap_read_lock(mm);
	vma = find_vma(mm, address);
	if (!vma || address < vma->vm_start || address >= vma->vm_end)
		goto out;

	pgd = pgd_offset(mm, address);
	p4d = p4d_offset(pgd, address);
	pud = pud_offset(p4d, address);
	pmd = pmd_offset(pud, address);
	if (pmd_none(*pmd))
		goto out;
	if (pmd_trans_huge(*pmd)) {
		present = pmd_present(*pmd);
		goto out;
	}

	ptep = pte_offset_map_lock(mm, pmd, address, &ptl);
	if (ptep) {
		present = pte_present(ptep_get(ptep));
		pte_unmap_unlock(ptep, ptl);
	}
out:
	mmap_read_unlock(mm);
	return present;
}

static void address_space_test_ranges(struct kunit *test)
{
	struct address_space *mapped_mapping;
	unsigned long mapped;
	struct address_space *file_mapping;
	struct file *mapped_file;
	struct file *file;
	unsigned int index;
	unsigned long pte_address;
	bool mapped_present;
	char value = 0x5a;
	int ret;

	file = address_space_test_file(test, ADDRESS_SPACE_TEST_PAGES);
	file_mapping = file->f_mapping;
	ret = address_space_test_fill(file_mapping, 0,
				      ADDRESS_SPACE_TEST_PAGES);
	KUNIT_ASSERT_EQ(test, 0, ret);

	truncate_pagecache_range(file_inode(file), PAGE_SIZE,
				 4 * PAGE_SIZE - 1);
	address_space_test_expect_range(test, file_mapping, 0, 0, true);
	address_space_test_expect_range(test, file_mapping, 1, 3, false);
	address_space_test_expect_range(test, file_mapping, 4,
					ADDRESS_SPACE_TEST_PAGES - 1, true);
	truncate_inode_pages(file_mapping, 0);
	fput(file);

	mapped_file = address_space_test_file(test, 4);
	mapped_mapping = mapped_file->f_mapping;
	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	mapped = vm_mmap(mapped_file, 0, 4 * PAGE_SIZE, PROT_READ | PROT_WRITE,
			 MAP_SHARED, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(mapped));

	for (index = 0; index < 4; index++) {
		KUNIT_ASSERT_EQ(test, 0,
				copy_to_user((void __user *)(mapped +
							     index * PAGE_SIZE),
					     &value, sizeof(value)));
		pte_address = mapped + index * PAGE_SIZE;
		mapped_present = address_space_test_pte_present(pte_address);
		KUNIT_EXPECT_TRUE_MSG(test, mapped_present, "initial page %u",
				      index);
	}

	unmap_mapping_range(mapped_mapping, PAGE_SIZE, 2 * PAGE_SIZE, 0);
	KUNIT_EXPECT_TRUE(test, address_space_test_pte_present(mapped));
	pte_address = mapped + PAGE_SIZE;
	KUNIT_EXPECT_FALSE(test, address_space_test_pte_present(pte_address));
	pte_address = mapped + 2 * PAGE_SIZE;
	KUNIT_EXPECT_FALSE(test, address_space_test_pte_present(pte_address));
	pte_address = mapped + 3 * PAGE_SIZE;
	KUNIT_EXPECT_TRUE(test, address_space_test_pte_present(pte_address));

	unmap_mapping_pages(mapped_mapping, 3, 0, false);
	KUNIT_EXPECT_TRUE(test, address_space_test_pte_present(mapped));
	KUNIT_EXPECT_FALSE(test, address_space_test_pte_present(pte_address));

	KUNIT_EXPECT_EQ(test, 0, vm_munmap(mapped, 4 * PAGE_SIZE));
	fput(mapped_file);
}

static int address_space_test_worker(void *data)
{
	struct address_space_test_worker *worker = data;
	unsigned int round;

	for (round = 0; round < ADDRESS_SPACE_TEST_ROUNDS; round++) {
		struct address_space *mapping;
		struct file *file;
		unsigned int index;
		int ret;

		file = shmem_file_setup("[address-space-state-worker]",
					ADDRESS_SPACE_TEST_PAGES * PAGE_SIZE,
					EMPTY_VMA_FLAGS);
		if (IS_ERR_OR_NULL(file)) {
			atomic_inc(&worker->errors);
			break;
		}
		mapping = file->f_mapping;

		for (index = 0; index < 6; index++) {
			struct folio *folio = folio_alloc(GFP_KERNEL, 0);

			if (!folio) {
				atomic_inc(&worker->errors);
				break;
			}
			ret = filemap_add_folio(mapping, folio, index,
						GFP_KERNEL);
			if (ret) {
				folio_put(folio);
				atomic_inc(&worker->errors);
				break;
			}
			folio_unlock(folio);
		}
		if (index != 6)
			atomic_inc(&worker->errors);

		truncate_inode_pages(mapping, 3 * PAGE_SIZE);
		for (index = 0; index < 3; index++) {
			if (!address_space_test_has_folio(mapping, index))
				atomic_inc(&worker->errors);
		}
		for (index = 3; index < 6; index++) {
			if (address_space_test_has_folio(mapping, index))
				atomic_inc(&worker->errors);
		}

		truncate_inode_pages(mapping, 0);
		if (!mapping_empty(mapping))
			atomic_inc(&worker->errors);
		fput(file);
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule_timeout_uninterruptible(1);
	return 0;
}

static void address_space_test_concurrent(struct kunit *test)
{
	struct address_space_test_worker workers[ADDRESS_SPACE_TEST_WORKERS];
	struct task_struct *tasks[ADDRESS_SPACE_TEST_WORKERS];
	bool timed_out = false;
	unsigned int index;

	memset(workers, 0, sizeof(workers));
	for (index = 0; index < ADDRESS_SPACE_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].index = index;
		tasks[index] = kthread_run(address_space_test_worker,
					   &workers[index],
					   "address-space-state-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ADDRESS_SPACE_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 ADDRESS_SPACE_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < ADDRESS_SPACE_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_ADDRESS_SPACE_STATE
static void address_space_test_native_controls(struct kunit *test)
{
	unsigned int stage;
	unsigned int failures;
	int result;

	for (stage = 0; stage < RUST_ADDRESS_SPACE_TEST_STAGE_COUNT; stage++) {
		rust_address_space_test_reset();
		rust_address_space_test_fail_next(stage);
		result = rust_address_space_test_simulate_failure(stage);
		failures = rust_address_space_test_failure_count();
		KUNIT_EXPECT_EQ_MSG(test, -ENOMEM, result, "stage %u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1U, failures, "stage %u", stage);
		KUNIT_EXPECT_GT_MSG(test, rust_address_space_test_count(stage),
				    0, "stage %u", stage);
	}
}
#endif

static struct kunit_case address_space_test_cases[] = {
	KUNIT_CASE(address_space_test_initialization_and_pages),
	KUNIT_CASE(address_space_test_final_truncate),
	KUNIT_CASE(address_space_test_invalidate_all),
	KUNIT_CASE(address_space_test_pagecache_and_size),
	KUNIT_CASE(address_space_test_ranges),
	KUNIT_CASE(address_space_test_concurrent),
#ifdef CONFIG_RUST_ADDRESS_SPACE_STATE
	KUNIT_CASE(address_space_test_native_controls),
#endif
	{}
};

static struct kunit_suite address_space_test_suite = {
	.name = "address_space_state",
	.test_cases = address_space_test_cases,
};

kunit_test_suite(address_space_test_suite);
