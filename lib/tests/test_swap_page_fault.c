// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/hugetlb.h>
#include <linux/kthread.h>
#include <linux/leafops.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/sched.h>
#include <linux/string.h>
#include <linux/swap.h>
#include <linux/swap-page-fault-rust.h>
#include <linux/swapops.h>
#include <linux/uaccess.h>

#define SWAP_FAULT_TEST_TIMEOUT (5 * HZ)
#define SWAP_FAULT_TEST_WORKERS 4

struct swap_fault_test_worker {
	struct completion done;
	struct mm_struct *mm;
	unsigned long address;
	atomic_t errors;
};

static unsigned long swap_fault_test_map_pages(struct kunit *test,
					       unsigned int pages)
{
	unsigned long address;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	address = vm_mmap(NULL, 0, pages * PAGE_SIZE, PROT_READ | PROT_WRITE,
			  MAP_PRIVATE | MAP_ANONYMOUS, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(address));
	return address;
}

static unsigned long swap_fault_test_map(struct kunit *test)
{
	return swap_fault_test_map_pages(test, 1);
}

static void swap_fault_test_unmap_pages(unsigned long address,
					unsigned int pages)
{
	if (address)
		vm_munmap(address, pages * PAGE_SIZE);
}

static void swap_fault_test_unmap(unsigned long address)
{
	swap_fault_test_unmap_pages(address, 1);
}

static void swap_fault_test_install(struct kunit *test, unsigned long address,
				    pte_t value)
{
	struct vm_area_struct *vma;
	struct mm_struct *mm = current->mm;
	/* Page-table lock. */
	spinlock_t *ptl;
	pud_t *pud;
	p4d_t *p4d;
	pmd_t *pmd;
	pgd_t *pgd;
	pte_t *ptep;

	KUNIT_ASSERT_NOT_NULL(test, mm);
	mmap_read_lock(mm);
	vma = find_vma(mm, address);
	KUNIT_ASSERT_NOT_NULL(test, vma);

	pgd = pgd_offset(mm, address);
	p4d = p4d_alloc(mm, pgd, address);
	KUNIT_ASSERT_NOT_NULL(test, p4d);
	pud = pud_alloc(mm, p4d, address);
	KUNIT_ASSERT_NOT_NULL(test, pud);
	pmd = pmd_alloc(mm, pud, address);
	KUNIT_ASSERT_NOT_NULL(test, pmd);
	KUNIT_ASSERT_EQ(test, 0, pte_alloc(mm, pmd));

	ptep = pte_offset_map_lock(mm, pmd, address, &ptl);
	KUNIT_ASSERT_NOT_NULL(test, ptep);
	set_pte_at(mm, address, ptep, value);
	pte_unmap_unlock(ptep, ptl);
	flush_tlb_range(vma, address, address + PAGE_SIZE);
	mmap_read_unlock(mm);
}

static pte_t swap_fault_test_read(struct kunit *test, unsigned long address)
{
	struct mm_struct *mm = current->mm;
	/* Page-table lock. */
	spinlock_t *ptl;
	pud_t *pud;
	p4d_t *p4d;
	pmd_t *pmd;
	pgd_t *pgd;
	pte_t value;
	pte_t *ptep;

	KUNIT_ASSERT_NOT_NULL(test, mm);
	mmap_read_lock(mm);
	pgd = pgd_offset(mm, address);
	p4d = p4d_offset(pgd, address);
	pud = pud_offset(p4d, address);
	pmd = pmd_offset(pud, address);
	KUNIT_ASSERT_FALSE(test, pmd_none(*pmd));
	ptep = pte_offset_map_lock(mm, pmd, address, &ptl);
	KUNIT_ASSERT_NOT_NULL(test, ptep);
	value = ptep_get(ptep);
	pte_unmap_unlock(ptep, ptl);
	mmap_read_unlock(mm);
	return value;
}

static void swap_fault_test_clear(struct kunit *test, unsigned long address)
{
	struct vm_area_struct *vma;
	struct mm_struct *mm = current->mm;
	/* Page-table lock. */
	spinlock_t *ptl;
	pud_t *pud;
	p4d_t *p4d;
	pmd_t *pmd;
	pgd_t *pgd;
	pte_t *ptep;

	KUNIT_ASSERT_NOT_NULL(test, mm);
	mmap_read_lock(mm);
	vma = find_vma(mm, address);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	pgd = pgd_offset(mm, address);
	p4d = p4d_offset(pgd, address);
	pud = pud_offset(p4d, address);
	pmd = pmd_offset(pud, address);
	if (pmd_none(*pmd))
		goto out;
	ptep = pte_offset_map_lock(mm, pmd, address, &ptl);
	if (!ptep)
		goto out;
#ifdef CONFIG_RUST_SWAP_PAGE_FAULT
	if (!pte_present(ptep_get(ptep))) {
		swp_entry_t entry = softleaf_from_pte(ptep_get(ptep));
		swp_entry_t mock = rust_helper_swap_fault_test_entry();

		if (softleaf_is_swap(entry) &&
		    swp_type(entry) == swp_type(mock))
			add_mm_counter(mm, MM_SWAPENTS, -1);
	}
#endif
	pte_clear(mm, address, ptep);
	pte_unmap_unlock(ptep, ptl);
	flush_tlb_range(vma, address, address + PAGE_SIZE);
out:
	mmap_read_unlock(mm);
}

static vm_fault_t swap_fault_test_handle_flags(struct kunit *test,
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

		mmap_read_lock(current->mm);
		vma = find_vma(current->mm, address);
		KUNIT_ASSERT_NOT_NULL(test, vma);
		ret = handle_mm_fault(vma, address, flags, NULL);
		if (ret & VM_FAULT_RETRY) {
			mmap_read_unlock(current->mm);
			continue;
		}
		if (!(ret & VM_FAULT_COMPLETED))
			mmap_read_unlock(current->mm);
		return ret;
	}

	KUNIT_FAIL(test, "swap fault kept returning VM_FAULT_RETRY");
	return VM_FAULT_SIGBUS;
}

static vm_fault_t swap_fault_test_handle(struct kunit *test,
					 unsigned long address)
{
	return swap_fault_test_handle_flags(test, address, false);
}

static __maybe_unused vm_fault_t
swap_fault_test_handle_write(struct kunit *test, unsigned long address)
{
	return swap_fault_test_handle_flags(test, address, true);
}

static __maybe_unused void swap_fault_test_prepare_anon(struct kunit *test,
							unsigned long address)
{
	struct vm_area_struct *vma;
	struct mm_struct *mm = current->mm;
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, mm);
	mmap_write_lock(mm);
	vma = find_vma(mm, address);
	if (!vma) {
		mmap_write_unlock(mm);
		KUNIT_FAIL(test, "mapped address is not covered by a VMA");
		return;
	}
#ifdef CONFIG_RUST_SWAP_PAGE_FAULT
	ret = rust_helper_swap_fault_test_prepare_anon(vma);
#else
	ret = 0;
#endif
	mmap_write_unlock(mm);
	KUNIT_ASSERT_EQ(test, 0, ret);
}

static void swap_fault_test_markers(struct kunit *test)
{
	unsigned long address;
	vm_fault_t ret;

	address = swap_fault_test_map(test);
	swap_fault_test_install(test, address,
				swp_entry_to_pte(make_guard_swp_entry()));
	ret = swap_fault_test_handle(test, address);
	KUNIT_EXPECT_EQ(test, VM_FAULT_SIGSEGV, ret & VM_FAULT_ERROR);
	swap_fault_test_clear(test, address);

	swap_fault_test_install(test, address,
				swp_entry_to_pte(make_poisoned_swp_entry()));
	ret = swap_fault_test_handle(test, address);
	KUNIT_EXPECT_EQ(test, VM_FAULT_HWPOISON, ret & VM_FAULT_ERROR);
	swap_fault_test_clear(test, address);
	swap_fault_test_unmap(address);
}

static void swap_fault_test_hwpoison_entry(struct kunit *test)
{
#ifndef CONFIG_MEMORY_FAILURE
	kunit_skip(test, "hardware poison entries need CONFIG_MEMORY_FAILURE");
#else
	unsigned long address;
	struct page *page;
	vm_fault_t ret;
	pte_t entry;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	entry = swp_entry_to_pte(make_hwpoison_entry(page));
	__free_page(page);

	address = swap_fault_test_map(test);
	swap_fault_test_install(test, address, entry);
	ret = swap_fault_test_handle(test, address);
	KUNIT_EXPECT_EQ(test, VM_FAULT_HWPOISON, ret & VM_FAULT_ERROR);
	swap_fault_test_clear(test, address);
	swap_fault_test_unmap(address);
#endif
}

static void swap_fault_test_missing_device(struct kunit *test)
{
	unsigned long address;
	pte_t before;
	pte_t after;
	vm_fault_t ret;

	address = swap_fault_test_map(test);
	swap_fault_test_install(test, address,
				swp_entry_to_pte(swp_entry(0, 1)));
	before = swap_fault_test_read(test, address);
	ret = swap_fault_test_handle(test, address);
	after = swap_fault_test_read(test, address);
	KUNIT_EXPECT_EQ(test, 0, ret & (VM_FAULT_ERROR | VM_FAULT_RETRY));
	KUNIT_EXPECT_TRUE(test, pte_same(before, after));
	swap_fault_test_clear(test, address);
	swap_fault_test_unmap(address);
}

static void swap_fault_test_complete_read(struct kunit *test)
{
#ifdef CONFIG_RUST_SWAP_PAGE_FAULT
	struct vm_area_struct *vma;
	struct mm_struct *mm;
	struct folio *folio;
	struct page *page;
	long anonpages;
	long swapents;
	/* Page-table lock. */
	spinlock_t *ptl;
	pud_t *pud;
	p4d_t *p4d;
	pmd_t *pmd;
	pgd_t *pgd;
	pte_t *ptep;
	pte_t value;
	swp_entry_t entry;
	vm_fault_t ret;
	unsigned long address;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	folio = page_folio(page);
	entry = rust_helper_swap_fault_test_entry();
	folio_set_swapbacked(folio);
	__folio_mark_uptodate(folio);
	folio_set_swapcache(folio);
	folio->swap = entry;
	folio->index = 0;
	rust_helper_swap_fault_test_set_folio(folio);

	address = swap_fault_test_map(test);
	mm = current->mm;
	KUNIT_ASSERT_NOT_NULL(test, mm);
	swap_fault_test_prepare_anon(test, address);
	add_mm_counter(mm, MM_SWAPENTS, 1);
	swap_fault_test_install(test, address, swp_entry_to_pte(entry));
	anonpages = get_mm_counter_sum(mm, MM_ANONPAGES);
	swapents = get_mm_counter_sum(mm, MM_SWAPENTS);

	ret = swap_fault_test_handle(test, address);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	KUNIT_EXPECT_EQ(test, anonpages + 1,
			get_mm_counter_sum(mm, MM_ANONPAGES));
	KUNIT_EXPECT_EQ(test, swapents - 1,
			get_mm_counter_sum(mm, MM_SWAPENTS));

	mmap_read_lock(mm);
	vma = find_vma(mm, address);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	pgd = pgd_offset(mm, address);
	p4d = p4d_offset(pgd, address);
	pud = pud_offset(p4d, address);
	pmd = pmd_offset(pud, address);
	ptep = pte_offset_map_lock(mm, pmd, address, &ptl);
	KUNIT_ASSERT_NOT_NULL(test, ptep);
	value = ptep_get(ptep);
	KUNIT_EXPECT_TRUE(test, pte_present(value));
	page = vm_normal_page(vma, address, value);
	KUNIT_ASSERT_NOT_NULL(test, page);
	folio = page_folio(page);
	KUNIT_EXPECT_TRUE(test, folio_test_anon(folio));
	KUNIT_EXPECT_EQ(test, 1, folio_mapcount(folio));
	pte_unmap_unlock(ptep, ptl);
	mmap_read_unlock(mm);

	rust_helper_swap_fault_test_clear_folio();
	swap_fault_test_clear(test, address);
	swap_fault_test_unmap(address);
#else
	kunit_skip(test,
		   "complete swap-in fixture needs the Rust implementation");
#endif
}

static void swap_fault_test_exclusive_write(struct kunit *test)
{
#ifdef CONFIG_RUST_SWAP_PAGE_FAULT
	struct vm_area_struct *vma;
	struct mm_struct *mm;
	struct folio *folio;
	struct page *page;
	/* Page-table lock. */
	spinlock_t *ptl;
	pud_t *pud;
	p4d_t *p4d;
	pmd_t *pmd;
	pgd_t *pgd;
	pte_t *ptep;
	pte_t value;
	swp_entry_t entry;
	vm_fault_t ret;
	unsigned long address;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	folio = page_folio(page);
	entry = rust_helper_swap_fault_test_entry();
	folio_set_swapbacked(folio);
	__folio_mark_uptodate(folio);
	folio_set_swapcache(folio);
	folio->swap = entry;
	folio->index = 0;
	rust_helper_swap_fault_test_set_folio(folio);

	address = swap_fault_test_map(test);
	mm = current->mm;
	KUNIT_ASSERT_NOT_NULL(test, mm);
	swap_fault_test_prepare_anon(test, address);
	add_mm_counter(mm, MM_SWAPENTS, 1);
	swap_fault_test_install(test, address,
				pte_swp_mkexclusive(swp_entry_to_pte(entry)));

	ret = swap_fault_test_handle_write(test, address);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);

	mmap_read_lock(mm);
	vma = find_vma(mm, address);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	pgd = pgd_offset(mm, address);
	p4d = p4d_offset(pgd, address);
	pud = pud_offset(p4d, address);
	pmd = pmd_offset(pud, address);
	ptep = pte_offset_map_lock(mm, pmd, address, &ptl);
	KUNIT_ASSERT_NOT_NULL(test, ptep);
	value = ptep_get(ptep);
	KUNIT_EXPECT_TRUE(test, pte_present(value));
	KUNIT_EXPECT_TRUE(test, pte_write(value));
	KUNIT_EXPECT_TRUE(test, pte_dirty(value));
	page = vm_normal_page(vma, address, value);
	KUNIT_ASSERT_NOT_NULL(test, page);
	folio = page_folio(page);
	KUNIT_EXPECT_TRUE(test, folio_test_anon(folio));
	KUNIT_EXPECT_TRUE(test, PageAnonExclusive(page));
	KUNIT_EXPECT_EQ(test, 1, folio_mapcount(folio));
	pte_unmap_unlock(ptep, ptl);
	mmap_read_unlock(mm);

	rust_helper_swap_fault_test_clear_folio();
	swap_fault_test_clear(test, address);
	swap_fault_test_unmap(address);
#else
	kunit_skip(test,
		   "exclusive swap-in fixture needs the Rust implementation");
#endif
}

static void swap_fault_test_large_folio(struct kunit *test)
{
#ifdef CONFIG_RUST_SWAP_PAGE_FAULT
	struct vm_area_struct *vma;
	struct mm_struct *mm;
	struct folio *folio;
	struct page *page;
	long anonpages;
	long swapents;
	/* Page-table lock. */
	spinlock_t *ptl;
	pud_t *pud;
	p4d_t *p4d;
	pmd_t *pmd;
	pgd_t *pgd;
	pte_t *ptep;
	pte_t value;
	swp_entry_t entry;
	vm_fault_t ret;
	unsigned long address;
	unsigned int index;

	folio = folio_alloc(GFP_KERNEL, 1);
	KUNIT_ASSERT_NOT_NULL(test, folio);
	entry = rust_helper_swap_fault_test_entry();
	folio_set_swapbacked(folio);
	__folio_mark_uptodate(folio);
	folio_set_swapcache(folio);
	folio->swap = entry;
	folio->index = 0;
	rust_helper_swap_fault_test_set_folio(folio);

	address = swap_fault_test_map_pages(test, 2);
	mm = current->mm;
	KUNIT_ASSERT_NOT_NULL(test, mm);
	swap_fault_test_prepare_anon(test, address);
	add_mm_counter(mm, MM_SWAPENTS, 2);
	for (index = 0; index < 2; index++) {
		swp_entry_t page_entry =
			swp_entry(swp_type(entry), swp_offset(entry) + index);

		swap_fault_test_install(test, address + index * PAGE_SIZE,
					swp_entry_to_pte(page_entry));
	}
	anonpages = get_mm_counter_sum(mm, MM_ANONPAGES);
	swapents = get_mm_counter_sum(mm, MM_SWAPENTS);

	ret = swap_fault_test_handle(test, address + PAGE_SIZE);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	KUNIT_EXPECT_EQ(test, anonpages + 2,
			get_mm_counter_sum(mm, MM_ANONPAGES));
	KUNIT_EXPECT_EQ(test, swapents - 2,
			get_mm_counter_sum(mm, MM_SWAPENTS));

	for (index = 0; index < 2; index++) {
		mmap_read_lock(mm);
		vma = find_vma(mm, address + index * PAGE_SIZE);
		KUNIT_ASSERT_NOT_NULL(test, vma);
		pgd = pgd_offset(mm, address + index * PAGE_SIZE);
		p4d = p4d_offset(pgd, address + index * PAGE_SIZE);
		pud = pud_offset(p4d, address + index * PAGE_SIZE);
		pmd = pmd_offset(pud, address + index * PAGE_SIZE);
		ptep = pte_offset_map_lock(mm, pmd, address + index * PAGE_SIZE,
					   &ptl);
		KUNIT_ASSERT_NOT_NULL(test, ptep);
		value = ptep_get(ptep);
		KUNIT_EXPECT_TRUE(test, pte_present(value));
		page = vm_normal_page(vma, address + index * PAGE_SIZE, value);
		KUNIT_ASSERT_NOT_NULL(test, page);
		KUNIT_EXPECT_PTR_EQ(test, folio, page_folio(page));
		pte_unmap_unlock(ptep, ptl);
		mmap_read_unlock(mm);
	}
	KUNIT_EXPECT_EQ(test, 2, folio_mapcount(folio));

	rust_helper_swap_fault_test_clear_folio();
	for (index = 0; index < 2; index++)
		swap_fault_test_clear(test, address + index * PAGE_SIZE);
	swap_fault_test_unmap_pages(address, 2);
#else
	kunit_skip(test, "large swap-in fixture needs the Rust implementation");
#endif
}

#ifdef CONFIG_RUST_SWAP_PAGE_FAULT
static __maybe_unused unsigned int swap_fault_test_count(unsigned int stage)
{
	return rust_swap_page_fault_test_count(stage);
}

static __maybe_unused unsigned int swap_fault_test_failure_count(void)
{
	return rust_swap_page_fault_test_failure_count();
}

static __maybe_unused void swap_fault_test_reset(void)
{
	rust_swap_page_fault_test_reset();
}
#else
static __maybe_unused unsigned int swap_fault_test_count(unsigned int stage)
{
	(void)stage;
	return 0;
}

static __maybe_unused unsigned int swap_fault_test_failure_count(void)
{
	return 0;
}

static __maybe_unused void swap_fault_test_reset(void)
{
}
#endif

static void swap_fault_test_failure_injection(struct kunit *test)
{
#ifdef CONFIG_RUST_SWAP_PAGE_FAULT
	unsigned long address;
	unsigned int swap_device_count;
	vm_fault_t ret;

	address = swap_fault_test_map(test);
	swap_fault_test_install(test, address,
				swp_entry_to_pte(swp_entry(0, 1)));

	swap_fault_test_reset();
#ifdef CONFIG_RUST_SWAP_PAGE_FAULT
	rust_helper_swap_fault_test_fail_next(RUST_SWAP_FAULT_TEST_PTE_UNMAP);
#endif
	ret = swap_fault_test_handle(test, address);
	KUNIT_EXPECT_EQ(test, 0, ret & (VM_FAULT_ERROR | VM_FAULT_RETRY));
	KUNIT_EXPECT_EQ(test, 1,
			swap_fault_test_count(RUST_SWAP_FAULT_TEST_PTE_UNMAP));

	swap_fault_test_reset();
#ifdef CONFIG_RUST_SWAP_PAGE_FAULT
	rust_helper_swap_fault_test_fail_next(RUST_SWAP_FAULT_TEST_SWAP_DEVICE);
#endif
	ret = swap_fault_test_handle(test, address);
	KUNIT_EXPECT_EQ(test, 0, ret & (VM_FAULT_ERROR | VM_FAULT_RETRY));
	swap_device_count =
		swap_fault_test_count(RUST_SWAP_FAULT_TEST_SWAP_DEVICE);
	KUNIT_EXPECT_EQ(test, 1, swap_device_count);
	KUNIT_EXPECT_EQ(test, 1, swap_fault_test_failure_count());

	swap_fault_test_reset();
	swap_fault_test_clear(test, address);
	swap_fault_test_unmap(address);
#else
	kunit_skip(test, "failure accounting needs the Rust implementation");
#endif
}

#ifdef CONFIG_RUST_SWAP_PAGE_FAULT
static unsigned long swap_fault_test_setup_mock_read(struct kunit *test,
						     struct folio **folio)
{
	struct mm_struct *mm;
	struct page *page;
	swp_entry_t entry;
	unsigned long address;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	*folio = page_folio(page);
	entry = rust_helper_swap_fault_test_entry();
	folio_set_swapbacked(*folio);
	__folio_mark_uptodate(*folio);
	folio_set_swapcache(*folio);
	(*folio)->swap = entry;
	(*folio)->index = 0;
	rust_helper_swap_fault_test_set_folio(*folio);

	address = swap_fault_test_map(test);
	mm = current->mm;
	KUNIT_ASSERT_NOT_NULL(test, mm);
	swap_fault_test_prepare_anon(test, address);
	add_mm_counter(mm, MM_SWAPENTS, 1);
	swap_fault_test_install(test, address, swp_entry_to_pte(entry));
	return address;
}
#endif

static void swap_fault_test_cache_miss_path(struct kunit *test)
{
#ifdef CONFIG_RUST_SWAP_PAGE_FAULT
	struct folio *folio;
	pte_t value;
	vm_fault_t ret;
	unsigned long address;

	address = swap_fault_test_setup_mock_read(test, &folio);
	rust_helper_swap_fault_test_set_cache_miss(true);
	swap_fault_test_reset();

	ret = swap_fault_test_handle(test, address);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	KUNIT_EXPECT_TRUE(test, ret & VM_FAULT_MAJOR);
	KUNIT_EXPECT_EQ(test, 1,
			swap_fault_test_count(RUST_SWAP_FAULT_TEST_SWAP_CACHE));
	KUNIT_EXPECT_EQ(test, 1,
			swap_fault_test_count(RUST_SWAP_FAULT_TEST_SWAPIN));
	KUNIT_EXPECT_EQ(test, 1,
			swap_fault_test_count(RUST_SWAP_FAULT_TEST_MAJOR));

	value = swap_fault_test_read(test, address);
	KUNIT_EXPECT_TRUE(test, pte_present(value));

	rust_helper_swap_fault_test_clear_folio();
	swap_fault_test_clear(test, address);
	swap_fault_test_unmap(address);
#else
	kunit_skip(test, "swapin fixture needs the Rust implementation");
#endif
}

static void swap_fault_test_nonexclusive_write(struct kunit *test)
{
#ifdef CONFIG_RUST_SWAP_PAGE_FAULT
	char expected[64];
	char actual[64];
	struct folio *folio;
	pte_t value;
	vm_fault_t ret;
	unsigned long address;
	unsigned int index;

	for (index = 0; index < sizeof(expected); index++)
		expected[index] = (char)(0x40 + index);
	memset(actual, 0, sizeof(actual));

	address = swap_fault_test_setup_mock_read(test, &folio);
	swap_fault_test_reset();
	ret = swap_fault_test_handle_write(test, address);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	KUNIT_EXPECT_EQ(test, 1,
			swap_fault_test_count(RUST_SWAP_FAULT_TEST_COW));
	KUNIT_EXPECT_EQ(test, 0,
			copy_to_user((void __user *)address, expected,
				     sizeof(expected)));
	KUNIT_EXPECT_EQ(test, 0,
			copy_from_user(actual, (void __user *)address,
				       sizeof(actual)));
	KUNIT_EXPECT_EQ(test, 0, memcmp(expected, actual, sizeof(expected)));

	value = swap_fault_test_read(test, address);
	KUNIT_EXPECT_TRUE(test, pte_present(value));
	KUNIT_EXPECT_TRUE(test, pte_write(value));
	KUNIT_EXPECT_TRUE(test, pte_dirty(value));

	rust_helper_swap_fault_test_clear_folio();
	swap_fault_test_clear(test, address);
	swap_fault_test_unmap(address);
#else
	kunit_skip(test, "non-exclusive swap-in fixture needs Rust");
#endif
}

static void swap_fault_test_large_layout_fallback(struct kunit *test)
{
#ifdef CONFIG_RUST_SWAP_PAGE_FAULT
	struct folio *folio;
	pte_t before;
	pte_t after;
	swp_entry_t entry;
	vm_fault_t ret;
	unsigned int large_layout_count;
	unsigned long address;

	folio = folio_alloc(GFP_KERNEL, 1);
	KUNIT_ASSERT_NOT_NULL(test, folio);
	entry = rust_helper_swap_fault_test_entry();
	folio_set_swapbacked(folio);
	__folio_mark_uptodate(folio);
	folio_set_swapcache(folio);
	folio->swap = entry;
	folio->index = 0;
	rust_helper_swap_fault_test_set_folio(folio);

	address = swap_fault_test_map_pages(test, 2);
	swap_fault_test_prepare_anon(test, address);
	add_mm_counter(current->mm, MM_SWAPENTS, 1);
	swap_fault_test_install(test, address, swp_entry_to_pte(entry));
	before = swap_fault_test_read(test, address);
	swap_fault_test_reset();

	ret = swap_fault_test_handle(test, address);
	after = swap_fault_test_read(test, address);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	KUNIT_EXPECT_TRUE(test, pte_same(before, after));
	large_layout_count =
		swap_fault_test_count(RUST_SWAP_FAULT_TEST_LARGE_LAYOUT);
	KUNIT_EXPECT_EQ(test, 1, large_layout_count);

	rust_helper_swap_fault_test_clear_folio();
	swap_fault_test_clear(test, address);
	swap_fault_test_unmap_pages(address, 2);
#else
	kunit_skip(test,
		   "large swapcache fixture needs the Rust implementation");
#endif
}

static void swap_fault_test_cow_failure(struct kunit *test)
{
#ifdef CONFIG_RUST_SWAP_PAGE_FAULT
	struct folio *folio;
	pte_t value;
	vm_fault_t ret;
	unsigned long address;

	address = swap_fault_test_setup_mock_read(test, &folio);
	swap_fault_test_reset();
	rust_helper_swap_fault_test_fail_next(RUST_SWAP_FAULT_TEST_COW);
	ret = swap_fault_test_handle_write(test, address);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	KUNIT_EXPECT_EQ(test, 1,
			swap_fault_test_count(RUST_SWAP_FAULT_TEST_COW));
	KUNIT_EXPECT_EQ(test, 1, swap_fault_test_failure_count());

	value = swap_fault_test_read(test, address);
	KUNIT_EXPECT_TRUE(test, pte_present(value));
	KUNIT_EXPECT_FALSE(test, pte_write(value));

	rust_helper_swap_fault_test_clear_folio();
	swap_fault_test_clear(test, address);
	swap_fault_test_unmap(address);
#else
	kunit_skip(test, "COW failure injection needs the Rust implementation");
#endif
}

static __maybe_unused int swap_fault_test_worker(void *data)
{
	struct swap_fault_test_worker *worker = data;
	struct vm_area_struct *vma;
	vm_fault_t ret;
	unsigned int attempt;

	kthread_use_mm(worker->mm);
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
				      FAULT_FLAG_DEFAULT | FAULT_FLAG_USER,
				      NULL);
		if (ret & VM_FAULT_RETRY) {
			mmap_read_unlock(worker->mm);
			continue;
		}
		if (!(ret & VM_FAULT_COMPLETED))
			mmap_read_unlock(worker->mm);
		if (ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE))
			atomic_inc(&worker->errors);
		break;
	}
	if (attempt == 4)
		atomic_inc(&worker->errors);
out:
	kthread_unuse_mm(worker->mm);
	mmput(worker->mm);
	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void swap_fault_test_concurrent(struct kunit *test)
{
#ifdef CONFIG_RUST_SWAP_PAGE_FAULT
	struct swap_fault_test_worker workers[SWAP_FAULT_TEST_WORKERS] = {};
	struct task_struct *tasks[SWAP_FAULT_TEST_WORKERS] = {};
	struct folio *folio;
	struct mm_struct *mm;
	pte_t value;
	unsigned long address;
	unsigned int index;
	bool timed_out = false;

	address = swap_fault_test_setup_mock_read(test, &folio);
	mm = current->mm;
	for (index = 0; index < SWAP_FAULT_TEST_WORKERS; index++) {
		workers[index].mm = mm;
		workers[index].address = address;
		atomic_set(&workers[index].errors, 0);
		init_completion(&workers[index].done);
		mmget(mm);
		tasks[index] = kthread_run(swap_fault_test_worker,
					   &workers[index],
					   "swap-page-fault-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < SWAP_FAULT_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 SWAP_FAULT_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < SWAP_FAULT_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);

	value = swap_fault_test_read(test, address);
	KUNIT_EXPECT_TRUE(test, pte_present(value));

	rust_helper_swap_fault_test_clear_folio();
	swap_fault_test_clear(test, address);
	swap_fault_test_unmap(address);
#else
	kunit_skip(test, "concurrent swap-in needs the Rust implementation");
#endif
}

static void swap_fault_test_deep_failures(struct kunit *test)
{
#ifdef CONFIG_RUST_SWAP_PAGE_FAULT
	static const struct {
		unsigned int stage;
		vm_fault_t result;
	} cases[] = {
		{ RUST_SWAP_FAULT_TEST_SWAP_CACHE, 0 },
		{ RUST_SWAP_FAULT_TEST_FOLIO_MATCH, 0 },
		{ RUST_SWAP_FAULT_TEST_PAGE_HWPOISON, VM_FAULT_HWPOISON },
		{ RUST_SWAP_FAULT_TEST_KSM_COPY, VM_FAULT_OOM },
		{ RUST_SWAP_FAULT_TEST_THROTTLE, VM_FAULT_OOM },
		{ RUST_SWAP_FAULT_TEST_PTE_RELOCK, VM_FAULT_SIGBUS },
		{ RUST_SWAP_FAULT_TEST_UPTODATE, VM_FAULT_SIGBUS },
		{ RUST_SWAP_FAULT_TEST_EXCLUSIVE, 0 },
		{ RUST_SWAP_FAULT_TEST_RMAP, VM_FAULT_HWPOISON },
		{ RUST_SWAP_FAULT_TEST_INSTALL, VM_FAULT_SIGBUS },
		{ RUST_SWAP_FAULT_TEST_FREE_SWAP, 0 },
	};
	unsigned long address;
	struct folio *folio;
	vm_fault_t result;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(cases); index++) {
		address = swap_fault_test_setup_mock_read(test, &folio);
		swap_fault_test_reset();
		rust_helper_swap_fault_test_fail_next(cases[index].stage);
		result = swap_fault_test_handle(test, address);
		KUNIT_EXPECT_EQ_MSG(test, cases[index].result,
				    result & (VM_FAULT_ERROR | VM_FAULT_RETRY),
				    "stage %u", cases[index].stage);
		KUNIT_EXPECT_EQ_MSG(test, 1, swap_fault_test_failure_count(),
				    "stage %u", cases[index].stage);
		KUNIT_EXPECT_EQ_MSG(test, 1,
				    swap_fault_test_count(cases[index].stage),
				    "stage %u", cases[index].stage);
		rust_helper_swap_fault_test_clear_folio();
		swap_fault_test_clear(test, address);
		swap_fault_test_unmap(address);
		swap_fault_test_reset();
	}
#else
	kunit_skip(test,
		   "deep failure injection needs the Rust implementation");
#endif
}

static struct kunit_case swap_fault_test_cases[] = {
	KUNIT_CASE(swap_fault_test_markers),
	KUNIT_CASE(swap_fault_test_hwpoison_entry),
	KUNIT_CASE(swap_fault_test_missing_device),
	KUNIT_CASE(swap_fault_test_complete_read),
	KUNIT_CASE(swap_fault_test_cache_miss_path),
	KUNIT_CASE(swap_fault_test_nonexclusive_write),
	KUNIT_CASE(swap_fault_test_exclusive_write),
	KUNIT_CASE(swap_fault_test_large_folio),
	KUNIT_CASE(swap_fault_test_large_layout_fallback),
	KUNIT_CASE(swap_fault_test_cow_failure),
	KUNIT_CASE(swap_fault_test_failure_injection),
	KUNIT_CASE(swap_fault_test_deep_failures),
	KUNIT_CASE(swap_fault_test_concurrent),
	{}
};

static struct kunit_suite swap_fault_test_suite = {
	.name = "swap_page_fault",
	.test_cases = swap_fault_test_cases,
};

kunit_test_suite(swap_fault_test_suite);
MODULE_DESCRIPTION("KUnit tests for swap and migration page faults");
MODULE_LICENSE("GPL");
