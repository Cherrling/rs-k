// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/fdtable.h>
#include <linux/file.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/mm_inline.h>
#include <linux/pagemap.h>
#include <linux/sched.h>
#include <linux/sched/task.h>
#include <linux/shmem_fs.h>
#include <linux/string.h>
#include <linux/userfaultfd_k.h>
#include <linux/uaccess.h>
#include <linux/write-protect-fault-rust.h>

#define WP_FAULT_TEST_TIMEOUT (5 * HZ)
#define WP_FAULT_TEST_WORKERS 4

struct wp_fault_test_state {
	bool present;
	bool write;
	bool dirty;
	bool uffd;
	bool anon;
	bool lru;
	unsigned long pfn;
	int mapcount;
	long anonpages;
	long filepages;
	long shmem;
};

struct wp_fault_test_pfn_fixture {
	unsigned long address;
	struct page *page;
	vm_flags_t saved_flags;
	const struct vm_operations_struct *saved_ops;
};

static atomic_t wp_fault_test_page_mkwrite_count = ATOMIC_INIT(0);
static atomic_t wp_fault_test_pfn_mkwrite_count = ATOMIC_INIT(0);

static vm_fault_t wp_fault_test_page_mkwrite(struct vm_fault *vmf)
{
	atomic_inc(&wp_fault_test_page_mkwrite_count);
	return 0;
}

static vm_fault_t wp_fault_test_pfn_mkwrite(struct vm_fault *vmf)
{
	atomic_inc(&wp_fault_test_pfn_mkwrite_count);
	return 0;
}

static const struct vm_operations_struct wp_fault_test_mkwrite_ops = {
	.page_mkwrite = wp_fault_test_page_mkwrite,
};

static const struct vm_operations_struct wp_fault_test_pfn_ops = {
	.pfn_mkwrite = wp_fault_test_pfn_mkwrite,
};

static unsigned long wp_fault_test_map(struct kunit *test,
				       unsigned long flags)
{
	unsigned long address;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	address = vm_mmap(NULL, 0, PAGE_SIZE, PROT_READ | PROT_WRITE,
			  flags, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(address));
	return address;
}

static void wp_fault_test_disable_thp(struct kunit *test,
				      unsigned long address)
{
#ifdef CONFIG_TRANSPARENT_HUGEPAGE
	KUNIT_ASSERT_EQ(test, 0,
			do_madvise(current->mm, address, PAGE_SIZE,
				   MADV_NOHUGEPAGE));
#else
	(void)test;
	(void)address;
#endif
}

static void wp_fault_test_unmap(unsigned long address)
{
	if (address)
		vm_munmap(address, PAGE_SIZE);
}

static vm_fault_t wp_fault_test_handle(struct kunit *test,
				       unsigned long address,
				       unsigned int extra_flags)
{
	unsigned int flags = FAULT_FLAG_DEFAULT | FAULT_FLAG_USER |
			     extra_flags;
	unsigned int attempt;

	for (attempt = 0; attempt < 4; attempt++) {
		struct vm_area_struct *vma;
		vm_fault_t ret;

		mmap_read_lock(current->mm);
		vma = find_vma(current->mm, address);
		KUNIT_ASSERT_NOT_NULL(test, vma);
		ret = handle_mm_fault(vma, address, flags, NULL);
		if (ret & VM_FAULT_RETRY)
			continue;
		if (!(ret & VM_FAULT_COMPLETED))
			mmap_read_unlock(current->mm);
		return ret;
	}

	KUNIT_FAIL(test, "write-protect fault kept returning VM_FAULT_RETRY");
	return VM_FAULT_SIGBUS;
}

static void wp_fault_test_force_readonly(struct kunit *test,
					 unsigned long address)
{
	struct vm_area_struct *vma;
	struct mm_struct *mm = current->mm;
	spinlock_t *ptl; /* Page-table lock. */
	pmd_t *pmd;
	pte_t *ptep;

	KUNIT_ASSERT_NOT_NULL(test, mm);
	mmap_read_lock(mm);
	vma = find_vma(mm, address);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	pmd = pmd_offset(pud_offset(p4d_offset(pgd_offset(mm, address),
					       address), address), address);
	KUNIT_ASSERT_FALSE(test, pmd_none(*pmd));
	ptep = pte_offset_map_lock(mm, pmd, address, &ptl);
	KUNIT_ASSERT_NOT_NULL(test, ptep);
	KUNIT_EXPECT_TRUE(test, pte_present(ptep_get(ptep)));
	ptep_set_wrprotect(mm, address, ptep);
	pte_unmap_unlock(ptep, ptl);
	flush_tlb_page(vma, address);
	mmap_read_unlock(mm);
}

static void wp_fault_test_snapshot(struct kunit *test,
				   unsigned long address,
				   struct wp_fault_test_state *state)
{
	struct vm_area_struct *vma;
	struct mm_struct *mm = current->mm;
	struct page *page = NULL;
	spinlock_t *ptl; /* Page-table lock. */
	pte_t value;
	pmd_t *pmd;
	pte_t *ptep;

	*state = (struct wp_fault_test_state){};
	KUNIT_ASSERT_NOT_NULL(test, mm);
	lru_add_drain_all();
	mmap_read_lock(mm);
	vma = find_vma(mm, address);
	if (!vma || address < vma->vm_start || address >= vma->vm_end) {
		mmap_read_unlock(mm);
		KUNIT_FAIL(test, "snapshot address is not covered by one VMA");
		return;
	}

	state->anonpages = get_mm_counter_sum(mm, MM_ANONPAGES);
	state->filepages = get_mm_counter_sum(mm, MM_FILEPAGES);
	state->shmem = get_mm_counter_sum(mm, MM_SHMEMPAGES);
	pmd = pmd_offset(pud_offset(p4d_offset(pgd_offset(mm, address),
					       address), address), address);
	if (pmd_none(*pmd))
		goto out;

	ptep = pte_offset_map_lock(mm, pmd, address, &ptl);
	if (!ptep)
		goto out;
	value = ptep_get(ptep);
	if (pte_present(value)) {
		struct folio *folio;

		state->present = true;
		state->write = pte_write(value);
		state->dirty = pte_dirty(value);
		state->uffd = pte_uffd(value);
		state->pfn = pte_pfn(value);
		page = vm_normal_page(vma, address, value);
		if (page) {
			folio = page_folio(page);
			state->anon = folio_test_anon(folio);
			state->lru = folio_test_lru(folio);
			state->mapcount = folio_mapcount(folio);
		}
	}
	pte_unmap_unlock(ptep, ptl);
out:
	mmap_read_unlock(mm);
}

#ifdef CONFIG_RUST_WRITE_PROTECT_FAULT
static unsigned int wp_fault_test_count(unsigned int stage)
{
	return rust_wp_fault_test_count(stage);
}

static void wp_fault_test_reset(void)
{
	rust_write_protect_fault_test_reset();
}

static void wp_fault_test_fail_next(unsigned int stage)
{
	rust_helper_wp_fault_test_fail_next(stage);
}
#else
static void wp_fault_test_reset(void)
{
}
#endif

static void wp_fault_test_private_reuse(struct kunit *test)
{
	struct wp_fault_test_state before;
	struct wp_fault_test_state after;
	unsigned long address;
#ifdef CONFIG_RUST_WRITE_PROTECT_FAULT
	unsigned long cow_pfn;
#endif
	char value = 0x5a;
	char readback = 0;
	vm_fault_t ret;

	address = wp_fault_test_map(test, MAP_PRIVATE | MAP_ANONYMOUS);
	wp_fault_test_disable_thp(test, address);
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_ASSERT_EQ(test, 0, ret & VM_FAULT_ERROR);
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user((void __user *)address, &value,
				     sizeof(value)));

	wp_fault_test_force_readonly(test, address);
	wp_fault_test_snapshot(test, address, &before);
	KUNIT_ASSERT_TRUE(test, before.present);
	KUNIT_ASSERT_TRUE(test, before.anon);
	KUNIT_ASSERT_FALSE(test, before.write);

	wp_fault_test_reset();
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	wp_fault_test_snapshot(test, address, &after);
	KUNIT_EXPECT_TRUE(test, after.present);
	KUNIT_EXPECT_TRUE(test, after.write);
	KUNIT_EXPECT_TRUE(test, after.anon);
	KUNIT_EXPECT_EQ(test, before.pfn, after.pfn);
	KUNIT_EXPECT_EQ(test, 1, after.mapcount);
	KUNIT_EXPECT_EQ(test, before.anonpages, after.anonpages);
	KUNIT_EXPECT_EQ(test, 0,
			copy_from_user(&readback, (void __user *)address,
				       sizeof(readback)));
	KUNIT_EXPECT_EQ(test, value, readback);

#ifdef CONFIG_RUST_WRITE_PROTECT_FAULT
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_REUSE));

	wp_fault_test_force_readonly(test, address);
	wp_fault_test_reset();
	wp_fault_test_fail_next(RUST_WP_FAULT_TEST_REUSE);
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_EXPECT_EQ(test, 0, ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE));
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_REUSE));
	KUNIT_EXPECT_EQ(test, 1, rust_wp_fault_test_failure_count());
	wp_fault_test_snapshot(test, address, &after);
	KUNIT_EXPECT_TRUE(test, after.present);
	KUNIT_EXPECT_FALSE(test, after.write);
	KUNIT_EXPECT_EQ(test, before.pfn, after.pfn);

	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);

	wp_fault_test_force_readonly(test, address);
	wp_fault_test_reset();
	wp_fault_test_fail_next(RUST_WP_FAULT_TEST_REUSE_CHECK);
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_EXPECT_EQ(test, 0, ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE));
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_REUSE_CHECK));
	KUNIT_EXPECT_EQ(test, 1, rust_wp_fault_test_failure_count());
	wp_fault_test_snapshot(test, address, &after);
	KUNIT_EXPECT_TRUE(test, after.present);
	KUNIT_EXPECT_TRUE(test, after.write);
	KUNIT_EXPECT_TRUE(test, after.anon);
	KUNIT_EXPECT_NE(test, before.pfn, after.pfn);
	cow_pfn = after.pfn;

	wp_fault_test_force_readonly(test, address);
	wp_fault_test_reset();
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_UNSHARE);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_UNSHARE));
	wp_fault_test_snapshot(test, address, &after);
	KUNIT_EXPECT_FALSE(test, after.write);
	KUNIT_EXPECT_EQ(test, cow_pfn, after.pfn);
#endif

	wp_fault_test_unmap(address);
}

static struct file *wp_fault_test_file(struct kunit *test)
{
	struct file *file;
	loff_t pos = 0;
	char value = 0x31;
	ssize_t written;

	file = shmem_file_setup("[write-protect-fault]", PAGE_SIZE,
				EMPTY_VMA_FLAGS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, file);
	written = kernel_write(file, &value, sizeof(value), &pos);
	KUNIT_ASSERT_EQ(test, sizeof(value), written);
	return file;
}

static unsigned long wp_fault_test_prepare_file_cow(struct kunit *test,
						    struct file *file)
{
	unsigned long address;
	vm_fault_t ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	address = vm_mmap(file, 0, PAGE_SIZE, PROT_READ | PROT_WRITE,
			  MAP_PRIVATE, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(address));
	wp_fault_test_disable_thp(test, address);
	ret = wp_fault_test_handle(test, address, 0);
	KUNIT_ASSERT_EQ(test, 0, ret & VM_FAULT_ERROR);
	wp_fault_test_force_readonly(test, address);
	return address;
}

static void wp_fault_test_file_cow(struct kunit *test)
{
	struct wp_fault_test_state before;
	struct wp_fault_test_state after;
	struct file *file;
	unsigned long address;
	loff_t pos = 0;
	char value = 0x74;
	char readback = 0;
	char file_value = 0;
	ssize_t read;
	vm_fault_t ret;

	file = wp_fault_test_file(test);
	address = wp_fault_test_prepare_file_cow(test, file);
	wp_fault_test_snapshot(test, address, &before);
	KUNIT_ASSERT_TRUE(test, before.present);
	KUNIT_ASSERT_FALSE(test, before.anon);

	wp_fault_test_reset();
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	KUNIT_EXPECT_EQ(test, 0,
			copy_to_user((void __user *)address, &value,
				     sizeof(value)));
	wp_fault_test_snapshot(test, address, &after);
	KUNIT_EXPECT_TRUE(test, after.present);
	KUNIT_EXPECT_TRUE(test, after.write);
	KUNIT_EXPECT_TRUE(test, after.anon);
	KUNIT_EXPECT_TRUE(test, after.lru);
	KUNIT_EXPECT_EQ(test, 1, after.mapcount);
	KUNIT_EXPECT_EQ(test, before.anonpages + 1, after.anonpages);
	KUNIT_EXPECT_EQ(test, before.shmem - 1, after.shmem);
	KUNIT_EXPECT_NE(test, before.pfn, after.pfn);
	KUNIT_EXPECT_EQ(test, 0,
			copy_from_user(&readback, (void __user *)address,
				       sizeof(readback)));
	KUNIT_EXPECT_EQ(test, value, readback);
	read = kernel_read(file, &file_value, sizeof(file_value), &pos);
	KUNIT_EXPECT_EQ(test, sizeof(file_value), read);
	KUNIT_EXPECT_EQ(test, 0x31, file_value);

#ifdef CONFIG_RUST_WRITE_PROTECT_FAULT
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_COW_INSTALL));
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_COW_RELEASE));
#endif
	wp_fault_test_unmap(address);
	fput(file);
}

#ifdef CONFIG_RUST_WRITE_PROTECT_FAULT
static void wp_fault_test_cow_failures(struct kunit *test)
{
	static const struct {
		unsigned int stage;
		vm_fault_t error;
	} cases[] = {
		{ RUST_WP_FAULT_TEST_NORMAL_PAGE, 0 },
		{ RUST_WP_FAULT_TEST_COW_REFERENCE, 0 },
		{ RUST_WP_FAULT_TEST_COW_UNMAP, 0 },
		{ RUST_WP_FAULT_TEST_COW_PREPARE, VM_FAULT_OOM },
		{ RUST_WP_FAULT_TEST_COW_ALLOC, VM_FAULT_OOM },
		{ RUST_WP_FAULT_TEST_COW_COPY, 0 },
		{ RUST_WP_FAULT_TEST_COW_NOTIFIER, 0 },
		{ RUST_WP_FAULT_TEST_COW_RELOCK, 0 },
		{ RUST_WP_FAULT_TEST_COW_ACCOUNT, 0 },
		{ RUST_WP_FAULT_TEST_COW_RMAP, 0 },
	};
	struct wp_fault_test_state before;
	struct wp_fault_test_state after;
	struct file *file;
	unsigned long address;
	unsigned int index;
	vm_fault_t ret;

	file = wp_fault_test_file(test);
	for (index = 0; index < ARRAY_SIZE(cases); index++) {
		address = wp_fault_test_prepare_file_cow(test, file);
		wp_fault_test_snapshot(test, address, &before);
		wp_fault_test_reset();
		wp_fault_test_fail_next(cases[index].stage);
		ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
		KUNIT_EXPECT_EQ_MSG(test, cases[index].error,
				    ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE),
				    "stage %u", cases[index].stage);
		KUNIT_EXPECT_EQ_MSG(test, 1,
				    wp_fault_test_count(cases[index].stage),
				    "stage %u", cases[index].stage);
		KUNIT_EXPECT_EQ_MSG(test, 1,
				    rust_wp_fault_test_failure_count(),
				    "stage %u", cases[index].stage);
		wp_fault_test_snapshot(test, address, &after);
		KUNIT_EXPECT_TRUE_MSG(test, after.present, "stage %u",
				      cases[index].stage);
		KUNIT_EXPECT_FALSE_MSG(test, after.anon, "stage %u",
				       cases[index].stage);
		KUNIT_EXPECT_EQ_MSG(test, before.pfn, after.pfn, "stage %u",
				    cases[index].stage);
		KUNIT_EXPECT_EQ_MSG(test, before.anonpages, after.anonpages,
				    "stage %u", cases[index].stage);
		KUNIT_EXPECT_EQ_MSG(test, before.filepages, after.filepages,
				    "stage %u", cases[index].stage);
		KUNIT_EXPECT_EQ_MSG(test, before.shmem, after.shmem,
				    "stage %u", cases[index].stage);
		wp_fault_test_unmap(address);
	}
	fput(file);
}
#endif

static void wp_fault_test_shared_page(struct kunit *test)
{
	const struct vm_operations_struct *saved_ops;
	struct wp_fault_test_state before;
	struct wp_fault_test_state after;
	struct vm_area_struct *vma;
	unsigned long address;
	char value = 0x45;
	char readback = 0;
	vm_fault_t ret;
	int callback_count;

	address = wp_fault_test_map(test, MAP_SHARED | MAP_ANONYMOUS);
	wp_fault_test_disable_thp(test, address);
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_ASSERT_EQ(test, 0, ret & VM_FAULT_ERROR);
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user((void __user *)address, &value,
				     sizeof(value)));

	mmap_write_lock(current->mm);
	vma = find_vma(current->mm, address);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	saved_ops = vma->vm_ops;
	vma->vm_ops = &wp_fault_test_mkwrite_ops;
	mmap_write_unlock(current->mm);

	wp_fault_test_force_readonly(test, address);
	wp_fault_test_snapshot(test, address, &before);
	KUNIT_ASSERT_TRUE(test, before.present);
	KUNIT_ASSERT_FALSE(test, before.anon);
	KUNIT_ASSERT_FALSE(test, before.write);
	callback_count = atomic_read(&wp_fault_test_page_mkwrite_count);
	wp_fault_test_reset();
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_EXPECT_EQ(test, 0, ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE));
	KUNIT_EXPECT_EQ(test, callback_count + 1,
			atomic_read(&wp_fault_test_page_mkwrite_count));
	wp_fault_test_snapshot(test, address, &after);
	KUNIT_EXPECT_TRUE(test, after.present);
	KUNIT_EXPECT_TRUE(test, after.write);
	KUNIT_EXPECT_TRUE(test, after.dirty);
	KUNIT_EXPECT_EQ(test, before.pfn, after.pfn);
	KUNIT_EXPECT_EQ(test, before.shmem, after.shmem);
	KUNIT_EXPECT_EQ(test, 0,
			copy_from_user(&readback, (void __user *)address,
				       sizeof(readback)));
	KUNIT_EXPECT_EQ(test, value, readback);
#ifdef CONFIG_RUST_WRITE_PROTECT_FAULT
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_SHARED_PAGE));
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_PAGE_MKWRITE));
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_SHARED_DIRTY));

	wp_fault_test_force_readonly(test, address);
	callback_count = atomic_read(&wp_fault_test_page_mkwrite_count);
	wp_fault_test_reset();
	wp_fault_test_fail_next(RUST_WP_FAULT_TEST_PAGE_MKWRITE);
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_EXPECT_EQ(test, 0, ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE));
	KUNIT_EXPECT_EQ(test, callback_count,
			atomic_read(&wp_fault_test_page_mkwrite_count));
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_PAGE_MKWRITE));
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_SHARED_PAGE));
	KUNIT_EXPECT_EQ(test, 1, rust_wp_fault_test_failure_count());

	wp_fault_test_force_readonly(test, address);
	wp_fault_test_reset();
	wp_fault_test_fail_next(RUST_WP_FAULT_TEST_SHARED_PAGE);
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_EXPECT_EQ(test, 0, ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE));
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_SHARED_PAGE));
	KUNIT_EXPECT_EQ(test, 1, rust_wp_fault_test_failure_count());
#endif

	mmap_write_lock(current->mm);
	vma = find_vma(current->mm, address);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	vma->vm_ops = saved_ops;
	mmap_write_unlock(current->mm);
	wp_fault_test_unmap(address);
}

static void wp_fault_test_shared_reuse(struct kunit *test)
{
	struct wp_fault_test_state before;
	struct wp_fault_test_state after;
	unsigned long address;
	vm_fault_t ret;

	address = wp_fault_test_map(test, MAP_SHARED | MAP_ANONYMOUS);
	wp_fault_test_disable_thp(test, address);
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_ASSERT_EQ(test, 0, ret & VM_FAULT_ERROR);
	wp_fault_test_force_readonly(test, address);
	wp_fault_test_snapshot(test, address, &before);
	wp_fault_test_reset();
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_EXPECT_EQ(test, 0, ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE));
	wp_fault_test_snapshot(test, address, &after);
	KUNIT_EXPECT_TRUE(test, after.write);
	KUNIT_EXPECT_EQ(test, before.pfn, after.pfn);
#ifdef CONFIG_RUST_WRITE_PROTECT_FAULT
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_SHARED_DIRTY));
	KUNIT_EXPECT_EQ(test, 0,
			wp_fault_test_count(RUST_WP_FAULT_TEST_PAGE_MKWRITE));
#endif
	wp_fault_test_unmap(address);
}

static void wp_fault_test_pfn_setup(struct kunit *test,
				    const struct vm_operations_struct *ops,
				    struct wp_fault_test_pfn_fixture *fixture)
{
	struct vm_area_struct *vma;
	vm_fault_t ret;

	memset(fixture, 0, sizeof(*fixture));
	fixture->address = wp_fault_test_map(test,
					     MAP_SHARED | MAP_ANONYMOUS);
	fixture->page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture->page);
	memset(page_address(fixture->page), 0x6b, PAGE_SIZE);

	mmap_write_lock(current->mm);
	vma = find_vma(current->mm, fixture->address);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	fixture->saved_flags = vma->vm_flags;
	fixture->saved_ops = vma->vm_ops;
	vma->vm_ops = ops;
	vm_flags_set(vma, VM_PFNMAP | VM_DONTEXPAND | VM_DONTDUMP);
	ret = vmf_insert_pfn(vma, fixture->address,
			    page_to_pfn(fixture->page));
	mmap_write_unlock(current->mm);
	KUNIT_ASSERT_EQ(test, VM_FAULT_NOPAGE, ret);
}

static void wp_fault_test_pfn_cleanup(struct wp_fault_test_pfn_fixture *fixture)
{
	struct vm_area_struct *vma;

	if (!fixture->address)
		goto free_page;
	mmap_write_lock(current->mm);
	vma = find_vma(current->mm, fixture->address);
	if (vma) {
		zap_special_vma_range(vma, fixture->address, PAGE_SIZE);
		vma_start_write(vma);
		vm_flags_reset(vma, fixture->saved_flags);
		vma->vm_ops = fixture->saved_ops;
	}
	mmap_write_unlock(current->mm);
	vm_munmap(fixture->address, PAGE_SIZE);
free_page:
	if (fixture->page)
		__free_page(fixture->page);
}

static void wp_fault_test_shared_pfn(struct kunit *test)
{
	struct wp_fault_test_pfn_fixture fixture;
	struct wp_fault_test_state before;
	struct wp_fault_test_state after;
	char readback = 0;
	int callback_count;
	vm_fault_t ret;

	wp_fault_test_pfn_setup(test, &wp_fault_test_pfn_ops, &fixture);
	wp_fault_test_force_readonly(test, fixture.address);
	wp_fault_test_snapshot(test, fixture.address, &before);
	KUNIT_EXPECT_TRUE(test, before.present);
	KUNIT_EXPECT_FALSE(test, before.write);

	callback_count = atomic_read(&wp_fault_test_pfn_mkwrite_count);
	wp_fault_test_reset();
	ret = wp_fault_test_handle(test, fixture.address, FAULT_FLAG_WRITE);
	KUNIT_EXPECT_EQ(test, 0, ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE));
	KUNIT_EXPECT_EQ(test, callback_count + 1,
			atomic_read(&wp_fault_test_pfn_mkwrite_count));
	wp_fault_test_snapshot(test, fixture.address, &after);
	KUNIT_EXPECT_TRUE(test, after.write);
	KUNIT_EXPECT_EQ(test, before.pfn, after.pfn);
	KUNIT_EXPECT_EQ(test, 0,
			copy_from_user(&readback,
				       (void __user *)fixture.address,
				       sizeof(readback)));
	KUNIT_EXPECT_EQ(test, 0x6b, readback);
#ifdef CONFIG_RUST_WRITE_PROTECT_FAULT
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_SHARED_PFN));
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_PFN_MKWRITE));
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_PFN_FINISH));

	wp_fault_test_force_readonly(test, fixture.address);
	callback_count = atomic_read(&wp_fault_test_pfn_mkwrite_count);
	wp_fault_test_reset();
	wp_fault_test_fail_next(RUST_WP_FAULT_TEST_PFN_MKWRITE);
	ret = wp_fault_test_handle(test, fixture.address, FAULT_FLAG_WRITE);
	KUNIT_EXPECT_EQ(test, 0, ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE));
	KUNIT_EXPECT_EQ(test, callback_count,
			atomic_read(&wp_fault_test_pfn_mkwrite_count));
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_PFN_MKWRITE));
	KUNIT_EXPECT_EQ(test, 1, rust_wp_fault_test_failure_count());

	wp_fault_test_force_readonly(test, fixture.address);
	wp_fault_test_reset();
	wp_fault_test_fail_next(RUST_WP_FAULT_TEST_SHARED_PFN);
	ret = wp_fault_test_handle(test, fixture.address, FAULT_FLAG_WRITE);
	KUNIT_EXPECT_EQ(test, 0, ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE));
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_SHARED_PFN));
	KUNIT_EXPECT_EQ(test, 1, rust_wp_fault_test_failure_count());
#endif
	wp_fault_test_pfn_cleanup(&fixture);

	wp_fault_test_pfn_setup(test, &wp_fault_test_mkwrite_ops, &fixture);
	wp_fault_test_force_readonly(test, fixture.address);
	callback_count = atomic_read(&wp_fault_test_pfn_mkwrite_count);
	wp_fault_test_reset();
	ret = wp_fault_test_handle(test, fixture.address, FAULT_FLAG_WRITE);
	KUNIT_EXPECT_EQ(test, 0, ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE));
	KUNIT_EXPECT_EQ(test, callback_count,
			atomic_read(&wp_fault_test_pfn_mkwrite_count));
	wp_fault_test_snapshot(test, fixture.address, &after);
	KUNIT_EXPECT_TRUE(test, after.write);
#ifdef CONFIG_RUST_WRITE_PROTECT_FAULT
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_SHARED_PFN));
	KUNIT_EXPECT_EQ(test, 0,
			wp_fault_test_count(RUST_WP_FAULT_TEST_PFN_MKWRITE));
#endif
	wp_fault_test_pfn_cleanup(&fixture);
}

#if defined(CONFIG_USERFAULTFD) && defined(CONFIG_RUST_WRITE_PROTECT_FAULT)
static void wp_fault_test_userfaultfd(struct kunit *test)
{
	struct wp_fault_test_state state;
	unsigned long address;
	char value = 0x3c;
	vm_fault_t ret;
	int fd;

	address = wp_fault_test_map(test, MAP_PRIVATE | MAP_ANONYMOUS);
	wp_fault_test_disable_thp(test, address);
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_ASSERT_EQ(test, 0, ret & VM_FAULT_ERROR);
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user((void __user *)address, &value,
				     sizeof(value)));
	fd = rust_helper_wp_fault_test_userfaultfd_setup(address,
							 address + PAGE_SIZE,
							 false);
	KUNIT_ASSERT_GE(test, fd, 0);
	wp_fault_test_snapshot(test, address, &state);
	KUNIT_ASSERT_TRUE(test, state.uffd);
	KUNIT_ASSERT_FALSE(test, state.write);

#ifdef CONFIG_RUST_WRITE_PROTECT_FAULT
	wp_fault_test_reset();
	wp_fault_test_fail_next(RUST_WP_FAULT_TEST_USERFAULTFD);
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_EXPECT_EQ(test, 0, ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE));
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_USERFAULTFD));
	KUNIT_EXPECT_EQ(test, 1, rust_wp_fault_test_failure_count());
	wp_fault_test_snapshot(test, address, &state);
	KUNIT_EXPECT_TRUE(test, state.present);
	KUNIT_EXPECT_TRUE(test, state.uffd);
	KUNIT_EXPECT_FALSE(test, state.write);
#endif
	wp_fault_test_unmap(address);
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));

	address = wp_fault_test_map(test, MAP_PRIVATE | MAP_ANONYMOUS);
	wp_fault_test_disable_thp(test, address);
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_ASSERT_EQ(test, 0, ret & VM_FAULT_ERROR);
	fd = rust_helper_wp_fault_test_userfaultfd_setup(address,
							 address + PAGE_SIZE,
							 true);
	KUNIT_ASSERT_GE(test, fd, 0);
	wp_fault_test_snapshot(test, address, &state);
	KUNIT_ASSERT_TRUE(test, state.uffd);

#ifdef CONFIG_RUST_WRITE_PROTECT_FAULT
	wp_fault_test_reset();
	wp_fault_test_fail_next(RUST_WP_FAULT_TEST_USERFAULTFD_CLEAR);
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_EXPECT_EQ(test, 0, ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE));
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_USERFAULTFD));
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(
				RUST_WP_FAULT_TEST_USERFAULTFD_CLEAR));
	KUNIT_EXPECT_EQ(test, 1, rust_wp_fault_test_failure_count());
#endif
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	wp_fault_test_snapshot(test, address, &state);
	KUNIT_EXPECT_FALSE(test, state.uffd);
	KUNIT_EXPECT_TRUE(test, state.write);
	wp_fault_test_unmap(address);
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));

	address = wp_fault_test_map(test, MAP_PRIVATE | MAP_ANONYMOUS);
	wp_fault_test_disable_thp(test, address);
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_ASSERT_EQ(test, 0, ret & VM_FAULT_ERROR);
	fd = rust_helper_wp_fault_test_userfaultfd_setup(address,
							 address + PAGE_SIZE,
							 true);
	KUNIT_ASSERT_GE(test, fd, 0);
	inc_tlb_flush_pending(current->mm);
	wp_fault_test_reset();
	wp_fault_test_fail_next(RUST_WP_FAULT_TEST_TLB_FLUSH);
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	dec_tlb_flush_pending(current->mm);
	KUNIT_EXPECT_EQ(test, 0, ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE));
	KUNIT_EXPECT_EQ(test, 1,
			wp_fault_test_count(RUST_WP_FAULT_TEST_TLB_FLUSH));
	KUNIT_EXPECT_EQ(test, 1, rust_wp_fault_test_failure_count());
	wp_fault_test_snapshot(test, address, &state);
	KUNIT_EXPECT_TRUE(test, state.present);
	KUNIT_EXPECT_FALSE(test, state.write);
	KUNIT_EXPECT_FALSE(test, state.uffd);
	wp_fault_test_unmap(address);
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}
#endif

struct wp_fault_test_fork_context {
	struct completion ready;
	struct completion done;
	unsigned long address;
	int write_result;
	int read_result;
	char readback;
};

static int wp_fault_test_fork_child(void *data)
{
	struct wp_fault_test_fork_context *context = data;
	char value = 0x6c;

	wait_for_completion(&context->ready);
	context->write_result =
		copy_to_user((void __user *)context->address, &value,
			     sizeof(value));
	context->read_result =
		copy_from_user(&context->readback,
			       (void __user *)context->address,
			       sizeof(context->readback));
	kthread_complete_and_exit(&context->done, 0);
}

static void wp_fault_test_fork_cow(struct kunit *test)
{
	struct wp_fault_test_fork_context context;
	struct wp_fault_test_state before;
	struct wp_fault_test_state after;
	struct kernel_clone_args args = {
		.flags = CLONE_UNTRACED | CLONE_AUTOREAP,
		.fn = wp_fault_test_fork_child,
		.fn_arg = &context,
		.name = "write-protect-fork",
		.kthread = 1,
	};
	unsigned long address;
	char value = 0x3a;
	char readback = 0;
	pid_t pid;
	vm_fault_t ret;

	memset(&context, 0, sizeof(context));
	init_completion(&context.ready);
	init_completion(&context.done);
	address = wp_fault_test_map(test, MAP_PRIVATE | MAP_ANONYMOUS);
	context.address = address;
	wp_fault_test_disable_thp(test, address);
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_ASSERT_EQ(test, 0, ret & VM_FAULT_ERROR);
	value = 0x3a;
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user((void __user *)address, &value,
				     sizeof(value)));
	wp_fault_test_snapshot(test, address, &before);
	KUNIT_ASSERT_TRUE(test, before.present);
	KUNIT_ASSERT_TRUE(test, before.anon);

	pid = kernel_clone(&args);
	KUNIT_ASSERT_GT(test, pid, 0);
	wp_fault_test_snapshot(test, address, &after);
	KUNIT_EXPECT_FALSE(test, after.write);
	wp_fault_test_reset();
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_UNSHARE);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	wp_fault_test_snapshot(test, address, &after);
	KUNIT_EXPECT_TRUE(test, after.present);
	KUNIT_EXPECT_FALSE(test, after.write);
	KUNIT_EXPECT_TRUE(test, after.anon);
	KUNIT_EXPECT_NE(test, before.pfn, after.pfn);
#ifdef CONFIG_RUST_WRITE_PROTECT_FAULT
	KUNIT_EXPECT_GE(test,
			wp_fault_test_count(RUST_WP_FAULT_TEST_COW_RMAP), 1);
	KUNIT_EXPECT_GE(test,
			wp_fault_test_count(RUST_WP_FAULT_TEST_COW_INSTALL), 1);
#endif

	KUNIT_EXPECT_EQ(test, 0,
			copy_to_user((void __user *)address, &value,
				     sizeof(value)));
	complete(&context.ready);
	KUNIT_ASSERT_NE(test, 0,
			wait_for_completion_timeout(&context.done,
						    WP_FAULT_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 0, context.write_result);
	KUNIT_EXPECT_EQ(test, 0, context.read_result);
	KUNIT_EXPECT_EQ(test, 0x6c, context.readback);
	readback = 0;
	KUNIT_EXPECT_EQ(test, 0,
			copy_from_user(&readback, (void __user *)address,
				       sizeof(readback)));
	KUNIT_EXPECT_EQ(test, 0x3a, readback);
	wp_fault_test_unmap(address);
}

struct wp_fault_test_worker {
	struct completion done;
	struct mm_struct *mm;
	unsigned long address;
	atomic_t errors;
};

static int wp_fault_test_worker(void *data)
{
	struct wp_fault_test_worker *worker = data;
	struct vm_area_struct *vma;
	vm_fault_t ret;
	unsigned int attempt;

	kthread_use_mm(worker->mm);
	for (attempt = 0; attempt < 4; attempt++) {
		mmap_read_lock(worker->mm);
		vma = find_vma(worker->mm, worker->address);
		if (!vma) {
			mmap_read_unlock(worker->mm);
			atomic_inc(&worker->errors);
			break;
		}
		ret = handle_mm_fault(vma, worker->address,
				      FAULT_FLAG_DEFAULT | FAULT_FLAG_WRITE |
					      FAULT_FLAG_USER,
				      NULL);
		if (ret & VM_FAULT_RETRY)
			continue;
		if (!(ret & VM_FAULT_COMPLETED))
			mmap_read_unlock(worker->mm);
		if (ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE))
			atomic_inc(&worker->errors);
		break;
	}
	if (attempt == 4)
		atomic_inc(&worker->errors);
	kthread_unuse_mm(worker->mm);
	mmput(worker->mm);
	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void wp_fault_test_concurrent(struct kunit *test)
{
	struct wp_fault_test_worker workers[WP_FAULT_TEST_WORKERS] = {};
	struct task_struct *tasks[WP_FAULT_TEST_WORKERS] = {};
	struct wp_fault_test_state state;
	struct vm_area_struct *vma;
	struct folio *folio = NULL;
	struct page *page;
	struct mm_struct *mm;
	unsigned long address;
	unsigned int index;
	bool timed_out = false;
	vm_fault_t ret;

	address = wp_fault_test_map(test, MAP_PRIVATE | MAP_ANONYMOUS);
	wp_fault_test_disable_thp(test, address);
	ret = wp_fault_test_handle(test, address, FAULT_FLAG_WRITE);
	KUNIT_ASSERT_EQ(test, 0, ret & VM_FAULT_ERROR);
	wp_fault_test_force_readonly(test, address);

	mmap_read_lock(current->mm);
	vma = find_vma(current->mm, address);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	{
		spinlock_t *ptl; /* Page-table lock. */
		pmd_t *pmd;
		pte_t *ptep;

		pmd = pmd_offset(pud_offset(p4d_offset(pgd_offset(current->mm,
								 address),
						       address), address),
				 address);
		ptep = pte_offset_map_lock(current->mm, pmd, address, &ptl);
		KUNIT_ASSERT_NOT_NULL(test, ptep);
		page = vm_normal_page(vma, address, ptep_get(ptep));
		KUNIT_ASSERT_NOT_NULL(test, page);
		folio = page_folio(page);
		folio_get(folio);
		pte_unmap_unlock(ptep, ptl);
	}
	mmap_read_unlock(current->mm);

	mm = current->mm;
	wp_fault_test_reset();
	for (index = 0; index < WP_FAULT_TEST_WORKERS; index++) {
		workers[index].mm = mm;
		workers[index].address = address;
		atomic_set(&workers[index].errors, 0);
		init_completion(&workers[index].done);
		mmget(mm);
		tasks[index] = kthread_run(wp_fault_test_worker,
					   &workers[index],
					   "write-protect-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < WP_FAULT_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 WP_FAULT_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < WP_FAULT_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
#ifdef CONFIG_RUST_WRITE_PROTECT_FAULT
	KUNIT_EXPECT_GE(test,
			wp_fault_test_count(RUST_WP_FAULT_TEST_REUSE) +
			wp_fault_test_count(RUST_WP_FAULT_TEST_COW_INSTALL),
			1);
#endif
	folio_put(folio);
	wp_fault_test_snapshot(test, address, &state);
	KUNIT_EXPECT_TRUE(test, state.present);
	KUNIT_EXPECT_TRUE(test, state.write);
	KUNIT_EXPECT_TRUE(test, state.anon);
	wp_fault_test_unmap(address);
}

static struct kunit_case wp_fault_test_cases[] = {
	KUNIT_CASE(wp_fault_test_private_reuse),
	KUNIT_CASE(wp_fault_test_file_cow),
	KUNIT_CASE(wp_fault_test_shared_page),
	KUNIT_CASE(wp_fault_test_shared_reuse),
	KUNIT_CASE(wp_fault_test_shared_pfn),
#ifdef CONFIG_RUST_WRITE_PROTECT_FAULT
	KUNIT_CASE(wp_fault_test_cow_failures),
#endif
#if defined(CONFIG_USERFAULTFD) && defined(CONFIG_RUST_WRITE_PROTECT_FAULT)
	KUNIT_CASE(wp_fault_test_userfaultfd),
#endif
	KUNIT_CASE(wp_fault_test_fork_cow),
	KUNIT_CASE(wp_fault_test_concurrent),
	{}
};

static struct kunit_suite wp_fault_test_suite = {
	.name = "write_protect_fault",
	.test_cases = wp_fault_test_cases,
};

kunit_test_suite(wp_fault_test_suite);

MODULE_DESCRIPTION("KUnit tests for write-protect and COW page faults");
MODULE_LICENSE("GPL");
