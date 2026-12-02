// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/file.h>
#include <linux/file-page-fault-rust.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/pagemap.h>
#include <linux/sched.h>
#include <linux/shmem_fs.h>
#include <linux/swap.h>
#include <linux/uaccess.h>

#define FILE_FAULT_TEST_TIMEOUT (5 * HZ)
#define FILE_FAULT_TEST_WORKERS 4
#define FILE_FAULT_TEST_ITERATIONS 32
#define FILE_FAULT_TEST_PAGES 8
#define FILE_FAULT_TEST_FAIL_PMDS 20
#define FILE_FAULT_TEST_FAIL_MASK \
	(VM_FAULT_ERROR | VM_FAULT_NOPAGE | VM_FAULT_RETRY)

struct file_fault_test_worker {
	struct completion done;
	struct mm_struct *mm;
	unsigned long address;
	unsigned int value;
	atomic_t errors;
};

struct file_fault_test_state {
	bool present;
	bool anon;
	bool lru;
	bool dirty;
	bool pmd_none;
	bool pmd_huge;
	int mapcount;
	long filepages;
	long anonpages;
	long shmem;
	long nrpages;
};

static struct file *file_fault_test_file(struct kunit *test,
					 unsigned long pages)
{
	struct file *file;

	file = shmem_file_setup("[file-page-fault]", pages * PAGE_SIZE,
				EMPTY_VMA_FLAGS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, file);
	return file;
}

static unsigned long file_fault_test_map(struct kunit *test, struct file *file,
					 unsigned long length,
					 unsigned long prot,
					 unsigned long flags,
					 unsigned long address)
{
	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	address = vm_mmap(file, address, length, prot, flags, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(address));
	return address;
}

static unsigned long
file_fault_test_map_offset(struct kunit *test, struct file *file,
			   unsigned long length, unsigned long prot,
			   unsigned long flags, unsigned long offset)
{
	unsigned long address;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	address = vm_mmap(file, 0, length, prot, flags, offset);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(address));
	return address;
}

static void file_fault_test_disable_thp(struct kunit *test,
					unsigned long address,
					unsigned long length)
{
#ifdef CONFIG_TRANSPARENT_HUGEPAGE
	KUNIT_ASSERT_EQ(test, 0,
			do_madvise(current->mm, address, length,
				   MADV_NOHUGEPAGE));
#else
	(void)test;
	(void)address;
	(void)length;
#endif
}

static void file_fault_test_fill(struct kunit *test, struct file *file,
				 unsigned long pages, unsigned int seed)
{
	loff_t pos;
	char value;
	ssize_t written;
	unsigned long index;

	for (index = 0; index < pages; index++) {
		value = seed + index;
		pos = index * PAGE_SIZE;
		written = kernel_write(file, &value, sizeof(value), &pos);
		KUNIT_ASSERT_EQ(test, sizeof(value), written);
	}
}

static char file_fault_test_read_file(struct kunit *test, struct file *file,
				      unsigned long index)
{
	loff_t pos = index * PAGE_SIZE;
	char value = 0;
	ssize_t read;

	read = kernel_read(file, &value, sizeof(value), &pos);
	KUNIT_ASSERT_EQ(test, sizeof(value), read);
	return value;
}

static void file_fault_test_unmap(unsigned long address, unsigned long length)
{
	if (address)
		vm_munmap(address, length);
}

/*
 * Returns with the mmap read lock held. The caller must release the lock
 * unless the fault result transferred that responsibility.
 */
static struct vm_area_struct *file_fault_test_lock_vma(struct kunit *test,
						       unsigned long address)
{
	struct vm_area_struct *vma;
	struct mm_struct *mm = current->mm;

	KUNIT_ASSERT_NOT_NULL(test, mm);
	mmap_read_lock(mm);
	vma = find_vma(mm, address);
	if (!vma || address < vma->vm_start || address >= vma->vm_end) {
		mmap_read_unlock(mm);
		KUNIT_FAIL(test, "fault address is not covered by one VMA");
		return NULL;
	}
	return vma;
}

static vm_fault_t file_fault_test_handle_locked(struct kunit *test,
						unsigned long address,
						bool write)
{
	struct vm_area_struct *vma;
	unsigned int flags = FAULT_FLAG_DEFAULT | FAULT_FLAG_USER;
	unsigned int attempt;

	if (write)
		flags |= FAULT_FLAG_WRITE;

	for (attempt = 0; attempt < 4; attempt++) {
		vm_fault_t ret;

		vma = file_fault_test_lock_vma(test, address);
		KUNIT_ASSERT_NOT_NULL(test, vma);
		ret = handle_mm_fault(vma, address, flags, NULL);
		if (ret & VM_FAULT_RETRY)
			continue;
		if (!(ret & VM_FAULT_COMPLETED))
			mmap_read_unlock(current->mm);
		return ret;
	}

	KUNIT_FAIL(test, "fault kept returning VM_FAULT_RETRY");
	return VM_FAULT_SIGBUS;
}

static void file_fault_test_snapshot(struct kunit *test, unsigned long address,
				     struct file *file,
				     struct file_fault_test_state *state)
{
	struct vm_area_struct *vma;
	struct mm_struct *mm = current->mm;
	struct page *page = NULL;
	spinlock_t *ptl; /* Page-table lock. */
	pte_t *ptep;
	pte_t pte;
	pgd_t *pgd;
	p4d_t *p4d;
	pud_t *pud;
	pmd_t *pmd;

	*state = (struct file_fault_test_state){};
	if (!mm) {
		KUNIT_FAIL(test, "no current mm");
		return;
	}

	lru_add_drain_all();
	mmap_read_lock(mm);
	vma = find_vma(mm, address);
	if (!vma || address < vma->vm_start || address >= vma->vm_end) {
		mmap_read_unlock(mm);
		KUNIT_FAIL(test, "snapshot address is not covered by one VMA");
		return;
	}

	state->filepages = get_mm_counter_sum(mm, MM_FILEPAGES);
	state->anonpages = get_mm_counter_sum(mm, MM_ANONPAGES);
	state->shmem = get_mm_counter_sum(mm, MM_SHMEMPAGES);
	if (file)
		state->nrpages = READ_ONCE(file->f_mapping->nrpages);

	pgd = pgd_offset(mm, address);
	p4d = p4d_offset(pgd, address);
	pud = pud_offset(p4d, address);
	pmd = pmd_offset(pud, address);
	state->pmd_none = pmd_none(*pmd);
	if (state->pmd_none)
		goto out;

	if (pmd_trans_huge(*pmd)) {
		state->pmd_huge = true;
		state->present = true;
		page = vm_normal_page_pmd(vma, address, *pmd);
	} else {
		ptep = pte_offset_map_lock(mm, pmd, address, &ptl);
		if (!ptep)
			goto out;
		pte = ptep_get(ptep);
		if (pte_present(pte)) {
			state->present = true;
			page = vm_normal_page(vma, address, pte);
		}
		pte_unmap_unlock(ptep, ptl);
	}

	if (page) {
		struct folio *folio = page_folio(page);

		state->anon = folio_test_anon(folio);
		state->lru = folio_test_lru(folio);
		state->dirty = folio_test_dirty(folio);
		state->mapcount = folio_mapcount(folio);
	}
out:
	mmap_read_unlock(mm);
}

#ifdef CONFIG_RUST_FILE_PAGE_FAULT
static unsigned int file_fault_test_count(unsigned int stage)
{
	return rust_file_page_fault_test_count(stage);
}

static void file_fault_test_reset(void)
{
	rust_file_page_fault_test_reset();
}
#else
static void file_fault_test_reset(void)
{
}
#endif

static void file_fault_test_read_cow_paths(struct kunit *test)
{
	struct file_fault_test_state state;
	struct file *file;
	unsigned long address;
	char value;
	char readback;
	vm_fault_t ret;
	long anonpages;
	long shmem;
#ifdef CONFIG_RUST_FILE_PAGE_FAULT
	unsigned int publishes;
#endif

	file = file_fault_test_file(test, 2);
	file_fault_test_fill(test, file, 2, 0x20);
	address = file_fault_test_map(test, file, PAGE_SIZE,
				      PROT_READ | PROT_WRITE, MAP_PRIVATE, 0);
	file_fault_test_disable_thp(test, address, PAGE_SIZE);
	anonpages = get_mm_counter_sum(current->mm, MM_ANONPAGES);
	shmem = get_mm_counter_sum(current->mm, MM_SHMEMPAGES);

	ret = file_fault_test_handle_locked(test, address, false);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	file_fault_test_snapshot(test, address, file, &state);
	KUNIT_EXPECT_TRUE(test, state.present);
	KUNIT_EXPECT_FALSE(test, state.anon);
	KUNIT_EXPECT_TRUE(test, state.lru);
	KUNIT_EXPECT_EQ(test, 1, state.mapcount);
	KUNIT_EXPECT_EQ(test, anonpages, state.anonpages);
	KUNIT_EXPECT_EQ(test, shmem + 1, state.shmem);
	KUNIT_EXPECT_EQ(test, 2, state.nrpages);
	KUNIT_EXPECT_EQ(test, 0,
			copy_from_user(&readback, (void __user *)address,
				       sizeof(readback)));
	KUNIT_EXPECT_EQ(test, 0x20, readback);

	file_fault_test_unmap(address, PAGE_SIZE);
	address = file_fault_test_map_offset(test, file, PAGE_SIZE,
					     PROT_READ | PROT_WRITE,
					     MAP_PRIVATE, PAGE_SIZE);
	file_fault_test_disable_thp(test, address, PAGE_SIZE);
	anonpages = get_mm_counter_sum(current->mm, MM_ANONPAGES);
	shmem = get_mm_counter_sum(current->mm, MM_SHMEMPAGES);

	ret = file_fault_test_handle_locked(test, address, true);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	file_fault_test_snapshot(test, address, file, &state);
	KUNIT_EXPECT_TRUE(test, state.present);
	KUNIT_EXPECT_TRUE(test, state.anon);
	KUNIT_EXPECT_TRUE(test, state.lru);
	KUNIT_EXPECT_EQ(test, 1, state.mapcount);
	KUNIT_EXPECT_EQ(test, anonpages + 1, state.anonpages);
	KUNIT_EXPECT_EQ(test, shmem, state.shmem);
	KUNIT_EXPECT_EQ(test, 0x21, file_fault_test_read_file(test, file, 1));

	value = 0x66;
	KUNIT_EXPECT_EQ(test, 0,
			copy_to_user((void __user *)address, &value,
				     sizeof(value)));
	readback = 0;
	KUNIT_EXPECT_EQ(test, 0,
			copy_from_user(&readback, (void __user *)address,
				       sizeof(readback)));
	KUNIT_EXPECT_EQ(test, value, readback);
	KUNIT_EXPECT_EQ(test, 0x21, file_fault_test_read_file(test, file, 1));

#ifdef CONFIG_RUST_FILE_PAGE_FAULT
	publishes = file_fault_test_count(RUST_FILE_FAULT_TEST_FINISH_PUBLISH);
#endif
	value = 0x67;
	ret = file_fault_test_handle_locked(test, address, true);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	KUNIT_EXPECT_EQ(test, 0,
			copy_to_user((void __user *)address, &value,
				     sizeof(value)));
	file_fault_test_snapshot(test, address, file, &state);
	KUNIT_EXPECT_TRUE(test, state.anon);
	KUNIT_EXPECT_EQ(test, anonpages + 1, state.anonpages);
#ifdef CONFIG_RUST_FILE_PAGE_FAULT
	value = file_fault_test_count(RUST_FILE_FAULT_TEST_FINISH_PUBLISH);
	KUNIT_EXPECT_EQ(test, publishes, value);
#endif

	file_fault_test_unmap(address, PAGE_SIZE);
	fput(file);
}

static void file_fault_test_shared_paths(struct kunit *test)
{
	struct file_fault_test_state state;
	struct file *file;
	unsigned long address;
	long filepages;
	long shmem;
	char value = 0x72;
	char readback = 0;
	vm_fault_t ret;

	file = file_fault_test_file(test, 2);
	file_fault_test_fill(test, file, 2, 0x30);
	address = file_fault_test_map(test, file, 2 * PAGE_SIZE,
				      PROT_READ | PROT_WRITE, MAP_SHARED, 0);
	file_fault_test_disable_thp(test, address, 2 * PAGE_SIZE);
	filepages = get_mm_counter_sum(current->mm, MM_FILEPAGES);
	shmem = get_mm_counter_sum(current->mm, MM_SHMEMPAGES);

	ret = file_fault_test_handle_locked(test, address + PAGE_SIZE, true);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	file_fault_test_snapshot(test, address + PAGE_SIZE, file, &state);
	KUNIT_EXPECT_TRUE(test, state.present);
	KUNIT_EXPECT_FALSE(test, state.anon);
	KUNIT_EXPECT_TRUE(test, state.lru);
	KUNIT_EXPECT_TRUE(test, state.dirty);
	KUNIT_EXPECT_EQ(test, 1, state.mapcount);
	KUNIT_EXPECT_EQ(test, filepages, state.filepages);
	KUNIT_EXPECT_EQ(test, shmem + 1, state.shmem);
	KUNIT_EXPECT_EQ(test, 2, state.nrpages);

	KUNIT_EXPECT_EQ(test, 0,
			copy_to_user((void __user *)(address + PAGE_SIZE),
				     &value, sizeof(value)));
	KUNIT_EXPECT_EQ(test, 0,
			copy_from_user(&readback,
				       (void __user *)(address + PAGE_SIZE),
				       sizeof(readback)));
	KUNIT_EXPECT_EQ(test, value, readback);
	KUNIT_EXPECT_EQ(test, value, file_fault_test_read_file(test, file, 1));

	ret = file_fault_test_handle_locked(test, address + PAGE_SIZE, true);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	file_fault_test_snapshot(test, address + PAGE_SIZE, file, &state);
	KUNIT_EXPECT_EQ(test, filepages, state.filepages);
	KUNIT_EXPECT_EQ(test, shmem + 1, state.shmem);

	file_fault_test_unmap(address, 2 * PAGE_SIZE);
	fput(file);
}

static void file_fault_test_missing_ops_and_stable(struct kunit *test)
{
	struct file_fault_test_state state;
	const struct vm_operations_struct *missing_ops;
	const struct vm_operations_struct *stable_ops;
	const struct vm_operations_struct *saved_ops;
	struct vm_area_struct *vma;
	struct mm_struct *mm;
	struct file *file;
	unsigned long address;
	long anonpages;
	vm_fault_t ret;
#ifdef CONFIG_RUST_FILE_PAGE_FAULT
	unsigned int stage;
#endif

	file = file_fault_test_file(test, 2);
	file_fault_test_fill(test, file, 2, 0x40);
	address = file_fault_test_map(test, file, 2 * PAGE_SIZE,
				      PROT_READ | PROT_WRITE, MAP_PRIVATE, 0);
	file_fault_test_disable_thp(test, address, 2 * PAGE_SIZE);
	mm = current->mm;

	mmap_write_lock(mm);
	vma = find_vma(mm, address);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	saved_ops = vma->vm_ops;
	missing_ops = &(const struct vm_operations_struct){
		.fault = NULL,
		.map_pages = saved_ops->map_pages,
		.page_mkwrite = saved_ops->page_mkwrite,
	};
	vma->vm_ops = missing_ops;
	mmap_write_unlock(mm);

	ret = file_fault_test_handle_locked(test, address, false);
	KUNIT_EXPECT_EQ(test, VM_FAULT_SIGBUS, ret & FILE_FAULT_TEST_FAIL_MASK);
#ifdef CONFIG_RUST_FILE_PAGE_FAULT
	stage = RUST_FILE_FAULT_TEST_MISSING_OPS;
	KUNIT_EXPECT_EQ(test, 1, file_fault_test_count(stage));
#endif
	file_fault_test_snapshot(test, address, file, &state);
	KUNIT_EXPECT_FALSE(test, state.present);

	mmap_write_lock(mm);
	vma = find_vma(mm, address);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	vma->vm_ops = saved_ops;
	mmap_write_unlock(mm);

	file_fault_test_unmap(address, 2 * PAGE_SIZE);
	address = file_fault_test_map(test, file, 2 * PAGE_SIZE,
				      PROT_READ | PROT_WRITE, MAP_PRIVATE, 0);
	file_fault_test_disable_thp(test, address, 2 * PAGE_SIZE);

	mmap_write_lock(mm);
	vma = find_vma(mm, address);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	saved_ops = vma->vm_ops;
	stable_ops = &(const struct vm_operations_struct){
		.fault = saved_ops->fault,
		.map_pages = NULL,
		.page_mkwrite = saved_ops->page_mkwrite,
	};
	vma->vm_ops = stable_ops;
	mmap_write_unlock(mm);

	anonpages = get_mm_counter_sum(mm, MM_ANONPAGES);
	mm_flags_set(MMF_UNSTABLE, mm);
	ret = file_fault_test_handle_locked(test, address, false);
	KUNIT_EXPECT_EQ(test, VM_FAULT_SIGBUS, ret & FILE_FAULT_TEST_FAIL_MASK);
	file_fault_test_snapshot(test, address, file, &state);
	KUNIT_EXPECT_FALSE(test, state.present);
	KUNIT_EXPECT_EQ(test, anonpages, state.anonpages);

	ret = file_fault_test_handle_locked(test, address + PAGE_SIZE, true);
	KUNIT_EXPECT_EQ(test, VM_FAULT_SIGBUS, ret & FILE_FAULT_TEST_FAIL_MASK);
	file_fault_test_snapshot(test, address + PAGE_SIZE, file, &state);
	KUNIT_EXPECT_FALSE(test, state.present);
	KUNIT_EXPECT_EQ(test, anonpages, state.anonpages);
	mm_flags_clear(MMF_UNSTABLE, mm);

	ret = file_fault_test_handle_locked(test, address, false);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	file_fault_test_snapshot(test, address, file, &state);
	KUNIT_EXPECT_TRUE(test, state.present);
	KUNIT_EXPECT_FALSE(test, state.anon);

	ret = file_fault_test_handle_locked(test, address + PAGE_SIZE, true);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	file_fault_test_snapshot(test, address + PAGE_SIZE, file, &state);
	KUNIT_EXPECT_TRUE(test, state.present);
	KUNIT_EXPECT_TRUE(test, state.anon);
	KUNIT_EXPECT_EQ(test, anonpages + 1, state.anonpages);

	mmap_write_lock(mm);
	vma = find_vma(mm, address);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	vma->vm_ops = saved_ops;
	mmap_write_unlock(mm);

	file_fault_test_unmap(address, 2 * PAGE_SIZE);
	fput(file);
}

static void file_fault_test_fault_around(struct kunit *test)
{
	struct file_fault_test_state state;
	struct file *file;
	unsigned long address;
	vm_fault_t ret;
#ifdef CONFIG_RUST_FILE_PAGE_FAULT
	unsigned int stage;
#endif

	file = file_fault_test_file(test, FILE_FAULT_TEST_PAGES);
	file_fault_test_fill(test, file, FILE_FAULT_TEST_PAGES, 0x50);
	address = file_fault_test_map(test, file,
				      FILE_FAULT_TEST_PAGES * PAGE_SIZE,
				      PROT_READ, MAP_PRIVATE, 0);
	file_fault_test_disable_thp(test, address,
				    FILE_FAULT_TEST_PAGES * PAGE_SIZE);
	file_fault_test_reset();

	ret = file_fault_test_handle_locked(test, address + 4 * PAGE_SIZE,
					    false);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
#ifdef CONFIG_RUST_FILE_PAGE_FAULT
	stage = RUST_FILE_FAULT_TEST_READ_AROUND;
	KUNIT_EXPECT_EQ(test, 1, file_fault_test_count(stage));
#endif

	file_fault_test_snapshot(test, address, file, &state);
	KUNIT_EXPECT_TRUE(test, state.present);
	KUNIT_EXPECT_FALSE(test, state.pmd_none);
	KUNIT_EXPECT_FALSE(test, state.pmd_huge);
	file_fault_test_snapshot(test, address + 3 * PAGE_SIZE, file, &state);
	KUNIT_EXPECT_TRUE(test, state.present);
	file_fault_test_snapshot(test, address + 7 * PAGE_SIZE, file, &state);
	KUNIT_EXPECT_TRUE(test, state.present);

	file_fault_test_unmap(address, FILE_FAULT_TEST_PAGES * PAGE_SIZE);
	fput(file);
}

static void file_fault_test_pmd_completion(struct kunit *test)
{
#ifdef CONFIG_TRANSPARENT_HUGEPAGE
	struct file_fault_test_state state;
	struct file *file;
	unsigned long hint;
	unsigned long address;
	unsigned long length = 2 * PMD_SIZE;
	vm_fault_t ret;
	long shmem;

	file = file_fault_test_file(test, PMD_SIZE / PAGE_SIZE);
	hint = file_fault_test_map(test, file, length, PROT_READ | PROT_WRITE,
				   MAP_SHARED, 0);
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(hint, length));
	hint = ALIGN(hint, PMD_SIZE);
	address = file_fault_test_map(test, file, PMD_SIZE,
				      PROT_READ | PROT_WRITE,
				      MAP_SHARED | MAP_FIXED_NOREPLACE, hint);
	if (address != hint) {
		file_fault_test_unmap(address, PMD_SIZE);
		fput(file);
		kunit_skip(test, "PMD-aligned remap was unavailable");
		return;
	}
	KUNIT_ASSERT_EQ(test, 0,
			do_madvise(current->mm, address, PMD_SIZE,
				   MADV_HUGEPAGE));
	shmem = get_mm_counter_sum(current->mm, MM_SHMEMPAGES);
	file_fault_test_reset();

	ret = file_fault_test_handle_locked(test, address, true);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	file_fault_test_snapshot(test, address, file, &state);
	KUNIT_EXPECT_TRUE(test, state.present);
	if (!state.pmd_huge) {
		file_fault_test_unmap(address, PMD_SIZE);
		fput(file);
		kunit_skip(test, "large shmem folio was not PMD mappable");
		return;
	}
	KUNIT_EXPECT_FALSE(test, state.anon);
	KUNIT_EXPECT_EQ(test, 1, state.mapcount);
	KUNIT_EXPECT_EQ(test, shmem + HPAGE_PMD_NR, state.shmem);

	file_fault_test_unmap(address, PMD_SIZE);
	fput(file);
#else
	kunit_skip(test, "CONFIG_TRANSPARENT_HUGEPAGE is disabled");
#endif
}

#ifdef CONFIG_RUST_FILE_PAGE_FAULT
static void file_fault_test_injected_stage(struct kunit *test,
					   struct file *file,
					   unsigned int stage,
					   unsigned long address, bool write,
					   vm_fault_t expected,
					   bool expect_present)
{
	struct file_fault_test_state state;
	vm_fault_t ret;

	file_fault_test_reset();
	rust_helper_file_fault_test_fail_next(stage);
	ret = file_fault_test_handle_locked(test, address, write);
	KUNIT_EXPECT_EQ(test, expected, ret & FILE_FAULT_TEST_FAIL_MASK);
	KUNIT_EXPECT_EQ(test, 1, file_fault_test_count(stage));
	KUNIT_EXPECT_EQ(test, 1, rust_file_page_fault_test_failure_count());
	file_fault_test_snapshot(test, address, file, &state);
	KUNIT_EXPECT_EQ(test, expect_present, state.present);
}

static void file_fault_test_injected_failures(struct kunit *test)
{
	struct file_fault_test_state state;
	const struct vm_operations_struct *ops;
	const struct vm_operations_struct *shared_ops;
	const struct vm_operations_struct *saved_ops;
	struct vm_area_struct *vma;
	struct mm_struct *mm;
	struct file *file;
	unsigned long address;
	unsigned long priv;
	unsigned long shared;
	unsigned long length = FILE_FAULT_TEST_FAIL_PMDS * PMD_SIZE;
	unsigned long stage_address;
	unsigned int stage;
	vm_fault_t ret;

	file = file_fault_test_file(test, FILE_FAULT_TEST_FAIL_PMDS * PMD_SIZE /
						  PAGE_SIZE);
	address = file_fault_test_map(test, file, length,
				      PROT_READ | PROT_WRITE, MAP_PRIVATE, 0);
	priv = ALIGN(address + PAGE_SIZE, PMD_SIZE);
	KUNIT_ASSERT_LT(test, priv + length, address + 2 * length);
	file_fault_test_disable_thp(test, address, length);
	mm = current->mm;

	mmap_write_lock(mm);
	vma = find_vma(mm, priv);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	saved_ops = vma->vm_ops;
	ops = &(const struct vm_operations_struct){
		.fault = NULL,
		.map_pages = saved_ops->map_pages,
		.page_mkwrite = saved_ops->page_mkwrite,
	};
	vma->vm_ops = ops;
	mmap_write_unlock(mm);

	file_fault_test_reset();
	stage = RUST_FILE_FAULT_TEST_MISSING_OPS;
	rust_helper_file_fault_test_fail_next(stage);
	ret = file_fault_test_handle_locked(test, priv, false);
	KUNIT_EXPECT_EQ(test, VM_FAULT_SIGBUS, ret & VM_FAULT_ERROR);
	KUNIT_EXPECT_EQ(test, 1, file_fault_test_count(stage));
	KUNIT_EXPECT_EQ(test, 1, rust_file_page_fault_test_failure_count());

	mmap_write_lock(mm);
	vma = find_vma(mm, priv);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	vma->vm_ops = saved_ops;
	mmap_write_unlock(mm);

	file_fault_test_injected_stage(test, file,
				       RUST_FILE_FAULT_TEST_READ_AROUND,
				       priv + PMD_SIZE, false, VM_FAULT_SIGBUS,
				       false);
	file_fault_test_injected_stage(test, file,
				       RUST_FILE_FAULT_TEST_READ_CAN_CALL,
				       priv + 2 * PMD_SIZE, false,
				       VM_FAULT_SIGBUS, false);
	file_fault_test_injected_stage(test, file,
				       RUST_FILE_FAULT_TEST_READ_DO_FAULT,
				       priv + 3 * PMD_SIZE, false,
				       VM_FAULT_SIGBUS, false);
	file_fault_test_injected_stage(test, file,
				       RUST_FILE_FAULT_TEST_COW_CAN_CALL,
				       priv + 4 * PMD_SIZE, true, VM_FAULT_OOM,
				       false);
	file_fault_test_injected_stage(test, file,
				       RUST_FILE_FAULT_TEST_COW_PREPARE,
				       priv + 5 * PMD_SIZE, true, VM_FAULT_OOM,
				       false);
	file_fault_test_injected_stage(test, file,
				       RUST_FILE_FAULT_TEST_COW_ALLOC,
				       priv + 6 * PMD_SIZE, true, VM_FAULT_OOM,
				       false);
	file_fault_test_injected_stage(test, file,
				       RUST_FILE_FAULT_TEST_COW_DO_FAULT,
				       priv + 7 * PMD_SIZE, true, VM_FAULT_OOM,
				       false);
	file_fault_test_injected_stage(test, file,
				       RUST_FILE_FAULT_TEST_FINISH_STABLE,
				       priv + 8 * PMD_SIZE, true,
				       VM_FAULT_SIGBUS, false);
	file_fault_test_injected_stage(test, file,
				       RUST_FILE_FAULT_TEST_FINISH_PMD,
				       priv + 9 * PMD_SIZE, true, 0, true);
	file_fault_test_injected_stage(test, file,
				       RUST_FILE_FAULT_TEST_FINISH_ALLOC,
				       priv + 10 * PMD_SIZE, true, VM_FAULT_OOM,
				       false);
	file_fault_test_injected_stage(test, file,
				       RUST_FILE_FAULT_TEST_FINISH_LOCK,
				       priv + 11 * PMD_SIZE, true,
				       VM_FAULT_NOPAGE, false);
	file_fault_test_injected_stage(test, file,
				       RUST_FILE_FAULT_TEST_FINISH_CHANGED,
				       priv + 12 * PMD_SIZE, true,
				       VM_FAULT_NOPAGE, false);
	file_fault_test_injected_stage(test, file,
				       RUST_FILE_FAULT_TEST_FINISH_PUBLISH,
				       priv + 13 * PMD_SIZE, true,
				       VM_FAULT_NOPAGE, false);

	file_fault_test_unmap(address, length);

	address = file_fault_test_map(test, file, length,
				      PROT_READ | PROT_WRITE, MAP_SHARED, 0);
	shared = ALIGN(address + PAGE_SIZE, PMD_SIZE);
	KUNIT_ASSERT_LT(test, shared + length, address + 2 * length);
	file_fault_test_disable_thp(test, address, length);

	file_fault_test_injected_stage(test, file,
				       RUST_FILE_FAULT_TEST_SHARED_CAN_CALL,
				       shared, true, VM_FAULT_OOM, false);
	file_fault_test_injected_stage(test, file,
				       RUST_FILE_FAULT_TEST_SHARED_DO_FAULT,
				       shared + PMD_SIZE, true, VM_FAULT_OOM,
				       false);

	mmap_write_lock(mm);
	vma = find_vma(mm, shared + 2 * PMD_SIZE);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	saved_ops = vma->vm_ops;
	shared_ops = &(const struct vm_operations_struct){
		.fault = saved_ops->fault,
		.map_pages = saved_ops->map_pages,
		.page_mkwrite = filemap_page_mkwrite,
	};
	vma->vm_ops = shared_ops;
	mmap_write_unlock(mm);

	file_fault_test_reset();
	stage = RUST_FILE_FAULT_TEST_SHARED_MKWRITE;
	rust_helper_file_fault_test_fail_next(stage);
	ret = file_fault_test_handle_locked(test, shared + 2 * PMD_SIZE, true);
	KUNIT_EXPECT_EQ(test, VM_FAULT_SIGBUS, ret & FILE_FAULT_TEST_FAIL_MASK);
	KUNIT_EXPECT_EQ(test, 1, file_fault_test_count(stage));
	KUNIT_EXPECT_EQ(test, 1, rust_file_page_fault_test_failure_count());
	file_fault_test_snapshot(test, shared + 2 * PMD_SIZE, file, &state);
	KUNIT_EXPECT_FALSE(test, state.present);

	mmap_write_lock(mm);
	vma = find_vma(mm, shared + 2 * PMD_SIZE);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	vma->vm_ops = saved_ops;
	mmap_write_unlock(mm);

	file_fault_test_reset();
	stage_address = shared + 3 * PMD_SIZE;
	ret = file_fault_test_handle_locked(test, stage_address, true);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	file_fault_test_snapshot(test, stage_address, file, &state);
	KUNIT_EXPECT_TRUE(test, state.present);
	KUNIT_EXPECT_EQ(test, 0, rust_file_page_fault_test_failure_count());

	file_fault_test_unmap(address, length);
	fput(file);
}
#endif

static int file_fault_test_worker(void *data)
{
	struct file_fault_test_worker *worker = data;
	unsigned int iteration;

	kthread_use_mm(worker->mm);
	for (iteration = 0; iteration < FILE_FAULT_TEST_ITERATIONS;
	     iteration++) {
		struct vm_area_struct *vma;
		char value = worker->value + iteration;
		vm_fault_t ret;
		unsigned int attempt;

		for (attempt = 0; attempt < 4; attempt++) {
			mmap_read_lock(worker->mm);
			vma = find_vma(worker->mm, worker->address);
			if (!vma || worker->address < vma->vm_start ||
			    worker->address + PAGE_SIZE > vma->vm_end) {
				mmap_read_unlock(worker->mm);
				atomic_inc(&worker->errors);
				goto out;
			}
			ret = handle_mm_fault(vma, worker->address,
					      FAULT_FLAG_DEFAULT |
						      FAULT_FLAG_WRITE |
						      FAULT_FLAG_USER,
					      NULL);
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
		if (copy_to_user((void __user *)worker->address, &value,
				 sizeof(value))) {
			atomic_inc(&worker->errors);
			break;
		}
	}
out:
	kthread_unuse_mm(worker->mm);
	mmput(worker->mm);

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void file_fault_test_concurrent(struct kunit *test)
{
	struct file_fault_test_worker workers[FILE_FAULT_TEST_WORKERS] = {};
	struct task_struct *tasks[FILE_FAULT_TEST_WORKERS] = {};
	struct file_fault_test_state state;
	struct mm_struct *mm;
	struct file *file;
	unsigned long address;
	unsigned int index;
	bool timed_out = false;
#ifdef CONFIG_RUST_FILE_PAGE_FAULT
	unsigned int shared_faults;
	unsigned int current_shared;
#endif

	file = file_fault_test_file(test, FILE_FAULT_TEST_WORKERS);
	address = file_fault_test_map(test, file,
				      FILE_FAULT_TEST_WORKERS * PAGE_SIZE,
				      PROT_READ | PROT_WRITE, MAP_SHARED, 0);
	file_fault_test_disable_thp(test, address,
				    FILE_FAULT_TEST_WORKERS * PAGE_SIZE);
	mm = current->mm;
	file_fault_test_reset();
#ifdef CONFIG_RUST_FILE_PAGE_FAULT
	shared_faults =
		file_fault_test_count(RUST_FILE_FAULT_TEST_SHARED_DO_FAULT);
#endif

	for (index = 0; index < FILE_FAULT_TEST_WORKERS; index++) {
		workers[index].mm = mm;
		workers[index].address = address + index * PAGE_SIZE;
		workers[index].value = 0x80 + index;
		atomic_set(&workers[index].errors, 0);
		init_completion(&workers[index].done);
		mmget(mm);
		tasks[index] = kthread_run(file_fault_test_worker,
					   &workers[index],
					   "file-page-fault-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < FILE_FAULT_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 FILE_FAULT_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < FILE_FAULT_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);

	for (index = 0; index < FILE_FAULT_TEST_WORKERS; index++) {
		file_fault_test_snapshot(test, address + index * PAGE_SIZE,
					 file, &state);
		KUNIT_EXPECT_TRUE(test, state.present);
		KUNIT_EXPECT_FALSE(test, state.anon);
	}
#ifdef CONFIG_RUST_FILE_PAGE_FAULT
	current_shared =
		file_fault_test_count(RUST_FILE_FAULT_TEST_SHARED_DO_FAULT);
	KUNIT_EXPECT_GE(test, current_shared,
			shared_faults + FILE_FAULT_TEST_WORKERS);
#endif

	file_fault_test_unmap(address, FILE_FAULT_TEST_WORKERS * PAGE_SIZE);
	fput(file);
}

static struct kunit_case file_page_fault_test_cases[] = {
	KUNIT_CASE(file_fault_test_read_cow_paths),
	KUNIT_CASE(file_fault_test_shared_paths),
	KUNIT_CASE(file_fault_test_missing_ops_and_stable),
	KUNIT_CASE(file_fault_test_fault_around),
	KUNIT_CASE(file_fault_test_pmd_completion),
#ifdef CONFIG_RUST_FILE_PAGE_FAULT
	KUNIT_CASE(file_fault_test_injected_failures),
#endif
	KUNIT_CASE(file_fault_test_concurrent),
	{}
};

static struct kunit_suite file_page_fault_test_suite = {
	.name = "file_page_fault",
	.test_cases = file_page_fault_test_cases,
};

kunit_test_suite(file_page_fault_test_suite);

MODULE_DESCRIPTION("KUnit tests for file-backed page faults");
MODULE_LICENSE("GPL");
