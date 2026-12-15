// SPDX-License-Identifier: GPL-2.0
/*
 * KUnit tests for direct native page-table map state entries.
 */

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/errno.h>
#include <linux/highmem.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/mm_inline.h>
#include <linux/page-table-map-state-rust.h>
#include <linux/pgtable.h>
#include <linux/sched.h>

#define PW_WORKERS 4
#define PW_ITERATIONS 16
#define PW_WORK_TIMEOUT (10 * HZ)

enum pw_stage {
	PW_ENTRY = RUST_PAGE_TABLE_MAP_STATE_STAGE_ENTRY,
	PW_COMPLETE = RUST_PAGE_TABLE_MAP_STATE_STAGE_COMPLETE,
};

enum pw_entry {
	PW_KERNEL_PREPARE = RUST_PAGE_TABLE_MAP_STATE_ENTRY_KERNEL_PREPARE,
	PW_KERNEL_COMPLETE = RUST_PAGE_TABLE_MAP_STATE_ENTRY_KERNEL_COMPLETE,
	PW_PAGE = RUST_PAGE_TABLE_MAP_STATE_ENTRY_PAGE,
	PW_PAGES = RUST_PAGE_TABLE_MAP_STATE_ENTRY_PAGES,
	PW_MAP = RUST_PAGE_TABLE_MAP_STATE_ENTRY_MAP,
	PW_MAP_ZERO = RUST_PAGE_TABLE_MAP_STATE_ENTRY_MAP_ZERO,
	PW_PFN_PROT = RUST_PAGE_TABLE_MAP_STATE_ENTRY_PFN_PROT,
	PW_PFN = RUST_PAGE_TABLE_MAP_STATE_ENTRY_PFN,
	PW_PAGE_MKWRITE = RUST_PAGE_TABLE_MAP_STATE_ENTRY_PAGE_MKWRITE,
	PW_MIXED = RUST_PAGE_TABLE_MAP_STATE_ENTRY_MIXED,
	PW_MIXED_MKWRITE = RUST_PAGE_TABLE_MAP_STATE_ENTRY_MIXED_MKWRITE,
	PW_REMAP_PREPARE = RUST_PAGE_TABLE_MAP_STATE_ENTRY_REMAP_PREPARE,
	PW_REMAP_COMPLETE = RUST_PAGE_TABLE_MAP_STATE_ENTRY_REMAP_COMPLETE,
	PW_REMAP = RUST_PAGE_TABLE_MAP_STATE_ENTRY_REMAP,
};

struct pw_retry_mark {
	u32 entry;
	u32 complete;
	u32 failures;
};

struct pw_worker {
	struct mm_struct *mm;
	struct vm_area_struct *pfn_vma;
	struct vm_area_struct *mixed_vma;
	unsigned long pfn_base;
	unsigned long mixed_base;
	unsigned long pfn;
	struct completion done;
	vm_fault_t fault;
	int error;
};

static u32 pw_count(u32 entry, u32 stage)
{
	return rust_page_table_map_state_test_count(entry, stage);
}

static struct pw_retry_mark pw_retry_begin(u32 entry)
{
	struct pw_retry_mark mark = {
		.entry = pw_count(entry, PW_ENTRY),
		.complete = pw_count(entry, PW_COMPLETE),
		.failures = rust_page_table_map_state_test_failures(),
	};

	rust_page_table_map_state_test_fail_next(entry);
	return mark;
}

static void pw_retry_expect_failed(struct kunit *test, u32 entry,
				   const struct pw_retry_mark *mark, int ret)
{
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_EQ(test, mark->entry + 1, pw_count(entry, PW_ENTRY));
	KUNIT_EXPECT_EQ(test, mark->complete, pw_count(entry, PW_COMPLETE));
	KUNIT_EXPECT_EQ(test, mark->failures + 1,
			rust_page_table_map_state_test_failures());
}

static void pw_retry_expect_fault_failed(struct kunit *test, u32 entry,
					 const struct pw_retry_mark *mark,
					 vm_fault_t ret)
{
	KUNIT_EXPECT_EQ(test, (vm_fault_t)VM_FAULT_SIGBUS, ret);
	KUNIT_EXPECT_EQ(test, mark->entry + 1, pw_count(entry, PW_ENTRY));
	KUNIT_EXPECT_EQ(test, mark->complete, pw_count(entry, PW_COMPLETE));
	KUNIT_EXPECT_EQ(test, mark->failures + 1,
			rust_page_table_map_state_test_failures());
}

static void pw_retry_expect_completed(struct kunit *test, u32 entry,
				      const struct pw_retry_mark *mark)
{
	KUNIT_EXPECT_EQ(test, mark->entry + 2, pw_count(entry, PW_ENTRY));
	KUNIT_EXPECT_EQ(test, mark->complete + 1, pw_count(entry, PW_COMPLETE));
	KUNIT_EXPECT_EQ(test, mark->failures + 1,
			rust_page_table_map_state_test_failures());
}

static unsigned long pw_map_fixed(struct kunit *test, unsigned long address,
				  unsigned long length, unsigned long prot,
				  unsigned long flags)
{
	unsigned long mapped;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	mapped = kunit_vm_mmap(test, NULL, address, length, prot,
			       flags | MAP_FIXED_NOREPLACE, 0);
	KUNIT_ASSERT_EQ(test, address, mapped);
	return mapped;
}

static void pw_free_page(void *data)
{
	__free_page(data);
}

static struct page *pw_alloc_page(struct kunit *test)
{
	struct page *page;

	page = alloc_page(GFP_KERNEL | __GFP_ZERO);
	KUNIT_ASSERT_NOT_NULL(test, page);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action_or_reset(test, pw_free_page, page));
	return page;
}

static struct vm_area_struct *pw_lookup_vma(struct kunit *test,
					    struct mm_struct *mm,
					    unsigned long start,
					    unsigned long end)
{
	struct vm_area_struct *vma;

	vma = find_vma(mm, start);
	KUNIT_EXPECT_NOT_NULL(test, vma);
	if (!vma)
		return NULL;
	KUNIT_EXPECT_EQ(test, start, vma->vm_start);
	KUNIT_EXPECT_EQ(test, end, vma->vm_end);
	return vma;
}

static pte_t pw_read_pte(struct mm_struct *mm, unsigned long addr)
{
	pgd_t *pgd;
	p4d_t *p4d;
	pud_t *pud;
	pmd_t *pmd;
	pte_t *pte;
	pte_t value = __pte(0);
	spinlock_t *ptl; /* protects the PTE page mapping */

	pgd = pgd_offset(mm, addr);
	if (pgd_none_or_clear_bad(pgd))
		return value;
	p4d = p4d_offset(pgd, addr);
	if (p4d_none_or_clear_bad(p4d))
		return value;
	pud = pud_offset(p4d, addr);
	if (pud_none(*pud))
		return value;
	pmd = pmd_offset(pud, addr);
	if (pmd_none(*pmd) || pmd_leaf(*pmd))
		return value;
	pte = pte_offset_map_lock(mm, pmd, addr, &ptl);
	if (!pte)
		return value;
	value = ptep_get(pte);
	pte_unmap_unlock(pte, ptl);
	return value;
}

static void pw_expect_no_pte(struct kunit *test, struct mm_struct *mm,
			     unsigned long addr)
{
	pmd_t *pmd;
	pgd_t *pgd;
	p4d_t *p4d;
	pud_t *pud;
	spinlock_t *ptl; /* protects the PTE page mapping */
	pte_t *pte;
	pte_t value;

	pgd = pgd_offset(mm, addr);
	if (pgd_none_or_clear_bad(pgd))
		return;
	p4d = p4d_offset(pgd, addr);
	if (p4d_none_or_clear_bad(p4d))
		return;
	pud = pud_offset(p4d, addr);
	if (pud_none(*pud))
		return;
	pmd = pmd_offset(pud, addr);
	if (pmd_none(*pmd) || pmd_leaf(*pmd))
		return;
	pte = pte_offset_map_lock(mm, pmd, addr, &ptl);
	if (!pte)
		return;
	value = ptep_get(pte);
	pte_unmap_unlock(pte, ptl);
	KUNIT_EXPECT_TRUE(test, pte_none(value));
}

static void pw_expect_page_pte(struct kunit *test, struct mm_struct *mm,
			       unsigned long addr, struct page *page)
{
	pte_t value = pw_read_pte(mm, addr);

	KUNIT_EXPECT_FALSE(test, pte_none(value));
	if (!pte_none(value))
		KUNIT_EXPECT_EQ(test, page_to_pfn(page), pte_pfn(value));
}

static void pw_expect_pfn_pte(struct kunit *test, struct mm_struct *mm,
			      unsigned long addr, unsigned long pfn)
{
	pte_t value = pw_read_pte(mm, addr);

	KUNIT_EXPECT_FALSE(test, pte_none(value));
	if (!pte_none(value)) {
		KUNIT_EXPECT_EQ(test, pfn, pte_pfn(value));
		KUNIT_EXPECT_TRUE(test, pte_special(value));
	}
}

static void pw_kernel_pages(struct kunit *test)
{
	static const unsigned long base = 0x40000000UL;
	static const unsigned long partial = 0x40200000UL;
	const unsigned long length = 2 * PAGE_SIZE;
	struct vm_area_desc desc = {};
	struct mmap_action action = {};
	struct page *pages[2];
	struct vm_area_struct *vma;
	struct mm_struct *mm;
	struct pw_retry_mark mark;
	int ret;

	pages[0] = pw_alloc_page(test);
	pages[1] = pw_alloc_page(test);
	pw_map_fixed(test, base, length, PROT_READ | PROT_WRITE,
		     MAP_SHARED | MAP_ANONYMOUS);
	pw_map_fixed(test, partial, length, PROT_READ | PROT_WRITE,
		     MAP_SHARED | MAP_ANONYMOUS);
	mm = current->mm;
	mmap_write_lock(mm);
	rust_page_table_map_state_test_reset();

	desc.mm = mm;
	desc.start = base;
	desc.end = base + length;
	mmap_action_map_kernel_pages(&desc, base, pages, ARRAY_SIZE(pages));
	mark = pw_retry_begin(PW_KERNEL_PREPARE);
	ret = map_kernel_pages_prepare(&desc);
	pw_retry_expect_failed(test, PW_KERNEL_PREPARE, &mark, ret);
	KUNIT_EXPECT_FALSE(test, vma_desc_test(&desc, VMA_MIXEDMAP_BIT));
	ret = map_kernel_pages_prepare(&desc);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, vma_desc_test(&desc, VMA_MIXEDMAP_BIT));
	pw_retry_expect_completed(test, PW_KERNEL_PREPARE, &mark);

	desc.action.remap.start = base;
	desc.action.remap.size = 3 * PAGE_SIZE;
	KUNIT_EXPECT_EQ(test, -EFAULT, map_kernel_pages_prepare(&desc));

	vma = pw_lookup_vma(test, mm, base, base + length);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}
	vma_set_flags_mask(vma, mk_vma_flags(VMA_MIXEDMAP_BIT));
	action.type = MMAP_MAP_KERNEL_PAGES;
	action.map_kernel.start = base;
	action.map_kernel.pages = pages;
	action.map_kernel.nr_pages = ARRAY_SIZE(pages);
	mark = pw_retry_begin(PW_KERNEL_COMPLETE);
	ret = map_kernel_pages_complete(vma, &action);
	pw_retry_expect_failed(test, PW_KERNEL_COMPLETE, &mark, ret);
	KUNIT_EXPECT_TRUE(test, pte_none(pw_read_pte(mm, base)));
	ret = map_kernel_pages_complete(vma, &action);
	KUNIT_EXPECT_EQ(test, 0, ret);
	pw_expect_page_pte(test, mm, base, pages[0]);
	pw_expect_page_pte(test, mm, base + PAGE_SIZE, pages[1]);
	pw_retry_expect_completed(test, PW_KERNEL_COMPLETE, &mark);

	vma = pw_lookup_vma(test, mm, partial, partial + length);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}
	vma_set_flags_mask(vma, mk_vma_flags(VMA_MIXEDMAP_BIT));
	action.map_kernel.start = partial;
	pages[1] = ZERO_PAGE(partial + PAGE_SIZE);
	ret = map_kernel_pages_complete(vma, &action);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	pw_expect_page_pte(test, mm, partial, pages[0]);
	pw_expect_no_pte(test, mm, partial + PAGE_SIZE);

	mmap_write_unlock(mm);
}

static void pw_page_entries(struct kunit *test)
{
	static const unsigned long page_base = 0x40400000UL;
	static const unsigned long pages_base = 0x40600000UL;
	const unsigned long length = 2 * PAGE_SIZE;
	struct vm_fault vmf = {};
	struct page *pages[4];
	struct vm_area_struct *vma;
	struct mm_struct *mm;
	struct pw_retry_mark mark;
	unsigned long remaining;
	int ret;

	for (unsigned int index = 0; index < ARRAY_SIZE(pages); index++)
		pages[index] = pw_alloc_page(test);
	pw_map_fixed(test, page_base, length, PROT_READ | PROT_WRITE,
		     MAP_SHARED | MAP_ANONYMOUS);
	pw_map_fixed(test, pages_base, length, PROT_READ | PROT_WRITE,
		     MAP_SHARED | MAP_ANONYMOUS);
	mm = current->mm;
	mmap_write_lock(mm);
	rust_page_table_map_state_test_reset();

	vma = pw_lookup_vma(test, mm, page_base, page_base + length);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}
	mark = pw_retry_begin(PW_PAGE);
	ret = vm_insert_page(vma, page_base, pages[0]);
	pw_retry_expect_failed(test, PW_PAGE, &mark, ret);
	KUNIT_EXPECT_FALSE(test, vma_test_any(vma, VMA_MIXEDMAP_BIT));
	ret = vm_insert_page(vma, page_base, pages[0]);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, vma_test_any(vma, VMA_MIXEDMAP_BIT));
	pw_expect_page_pte(test, mm, page_base, pages[0]);
	pw_retry_expect_completed(test, PW_PAGE, &mark);
	KUNIT_EXPECT_EQ(test, -EBUSY, vm_insert_page(vma, page_base, pages[0]));
	KUNIT_EXPECT_EQ(test, -EFAULT,
			vm_insert_page(vma, page_base + length, pages[1]));

	vmf.vma = vma;
	vmf.address = page_base + PAGE_SIZE;
	mark = pw_retry_begin(PW_PAGE_MKWRITE);
	ret = vmf_insert_page_mkwrite(&vmf, pages[1], true);
	pw_retry_expect_fault_failed(test, PW_PAGE_MKWRITE, &mark, ret);
	ret = vmf_insert_page_mkwrite(&vmf, pages[1], true);
	KUNIT_EXPECT_EQ(test, (vm_fault_t)VM_FAULT_NOPAGE, ret);
	pw_expect_page_pte(test, mm, page_base + PAGE_SIZE, pages[1]);
	KUNIT_EXPECT_TRUE(test, pte_young(pw_read_pte(mm, vmf.address)));
	KUNIT_EXPECT_TRUE(test, pte_dirty(pw_read_pte(mm, vmf.address)));
	KUNIT_EXPECT_TRUE(test, pte_write(pw_read_pte(mm, vmf.address)));
	pw_retry_expect_completed(test, PW_PAGE_MKWRITE, &mark);

	vma = pw_lookup_vma(test, mm, pages_base, pages_base + length);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}
	remaining = 2;
	mark = pw_retry_begin(PW_PAGES);
	ret = vm_insert_pages(vma, pages_base, &pages[2], &remaining);
	pw_retry_expect_failed(test, PW_PAGES, &mark, ret);
	KUNIT_EXPECT_EQ(test, 2UL, remaining);
	ret = vm_insert_pages(vma, pages_base, &pages[2], &remaining);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0UL, remaining);
	pw_expect_page_pte(test, mm, pages_base, pages[2]);
	pw_expect_page_pte(test, mm, pages_base + PAGE_SIZE, pages[3]);
	pw_retry_expect_completed(test, PW_PAGES, &mark);

	mmap_write_unlock(mm);
}

static void pw_map_entries(struct kunit *test)
{
	static const unsigned long map_base = 0x40800000UL;
	static const unsigned long zero_base = 0x40a00000UL;
	const unsigned long length = 2 * PAGE_SIZE;
	struct page *pages[3];
	struct vm_area_struct *vma;
	struct mm_struct *mm;
	struct pw_retry_mark mark;
	int ret;

	for (unsigned int index = 0; index < ARRAY_SIZE(pages); index++)
		pages[index] = pw_alloc_page(test);
	pw_map_fixed(test, map_base, length, PROT_READ | PROT_WRITE,
		     MAP_SHARED | MAP_ANONYMOUS);
	pw_map_fixed(test, zero_base, length, PROT_READ | PROT_WRITE,
		     MAP_SHARED | MAP_ANONYMOUS);
	mm = current->mm;
	mmap_write_lock(mm);
	rust_page_table_map_state_test_reset();

	vma = pw_lookup_vma(test, mm, map_base, map_base + length);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}
	vma->vm_pgoff = 1;
	KUNIT_EXPECT_EQ(test, -ENXIO, vm_map_pages(vma, pages, 1));
	KUNIT_EXPECT_EQ(test, -ENXIO, vm_map_pages(vma, pages, 2));
	mark = pw_retry_begin(PW_MAP);
	ret = vm_map_pages(vma, pages, ARRAY_SIZE(pages));
	pw_retry_expect_failed(test, PW_MAP, &mark, ret);
	ret = vm_map_pages(vma, pages, ARRAY_SIZE(pages));
	KUNIT_EXPECT_EQ(test, 0, ret);
	pw_expect_page_pte(test, mm, map_base, pages[1]);
	pw_expect_page_pte(test, mm, map_base + PAGE_SIZE, pages[2]);
	pw_retry_expect_completed(test, PW_MAP, &mark);
	vma->vm_pgoff = 0;

	vma = pw_lookup_vma(test, mm, zero_base, zero_base + length);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}
	vma->vm_pgoff = 2;
	KUNIT_EXPECT_EQ(test, -ENXIO, vm_map_pages_zero(vma, pages, 0));
	mark = pw_retry_begin(PW_MAP_ZERO);
	ret = vm_map_pages_zero(vma, pages, 2);
	pw_retry_expect_failed(test, PW_MAP_ZERO, &mark, ret);
	ret = vm_map_pages_zero(vma, pages, 2);
	KUNIT_EXPECT_EQ(test, 0, ret);
	pw_expect_page_pte(test, mm, zero_base, pages[0]);
	pw_expect_page_pte(test, mm, zero_base + PAGE_SIZE, pages[1]);
	pw_retry_expect_completed(test, PW_MAP_ZERO, &mark);
	vma->vm_pgoff = 0;

	mmap_write_unlock(mm);
}

static void pw_pfn_entries(struct kunit *test)
{
	static const unsigned long pfn_base = 0x40c00000UL;
	static const unsigned long mixed_base = 0x40e00000UL;
	static const unsigned long zero_base = 0x41000000UL;
	const unsigned long length = 2 * PAGE_SIZE;
	struct page *pages[3];
	struct vm_area_struct *vma;
	struct mm_struct *mm;
	struct pw_retry_mark mark;
	unsigned long pfn;
	vm_fault_t fault;

	for (unsigned int index = 0; index < ARRAY_SIZE(pages); index++)
		pages[index] = pw_alloc_page(test);
	pw_map_fixed(test, pfn_base, length, PROT_READ | PROT_WRITE,
		     MAP_SHARED | MAP_ANONYMOUS);
	pw_map_fixed(test, mixed_base, length, PROT_READ | PROT_WRITE,
		     MAP_PRIVATE | MAP_ANONYMOUS);
	pw_map_fixed(test, zero_base, PAGE_SIZE, PROT_READ | PROT_WRITE,
		     MAP_PRIVATE | MAP_ANONYMOUS);
	mm = current->mm;
	mmap_write_lock(mm);
	rust_page_table_map_state_test_reset();

	vma = pw_lookup_vma(test, mm, pfn_base, pfn_base + length);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}
	vma_set_flags_mask(vma, mk_vma_flags(VMA_PFNMAP_BIT));
	pfn = page_to_pfn(pages[0]);
	mark = pw_retry_begin(PW_PFN_PROT);
	fault = vmf_insert_pfn_prot(vma, pfn_base, pfn, vma->vm_page_prot);
	pw_retry_expect_fault_failed(test, PW_PFN_PROT, &mark, fault);
	fault = vmf_insert_pfn_prot(vma, pfn_base, pfn, vma->vm_page_prot);
	KUNIT_EXPECT_EQ(test, (vm_fault_t)VM_FAULT_NOPAGE, fault);
	pw_expect_pfn_pte(test, mm, pfn_base, pfn);
	pw_retry_expect_completed(test, PW_PFN_PROT, &mark);
	KUNIT_EXPECT_EQ(test, (vm_fault_t)VM_FAULT_SIGBUS,
			vmf_insert_pfn_prot(vma, pfn_base + length, pfn,
					    vma->vm_page_prot));

	mark = pw_retry_begin(PW_PFN);
	fault = vmf_insert_pfn(vma, pfn_base + PAGE_SIZE, pfn);
	pw_retry_expect_fault_failed(test, PW_PFN, &mark, fault);
	fault = vmf_insert_pfn(vma, pfn_base + PAGE_SIZE, pfn);
	KUNIT_EXPECT_EQ(test, (vm_fault_t)VM_FAULT_NOPAGE, fault);
	pw_expect_pfn_pte(test, mm, pfn_base + PAGE_SIZE, pfn);
	pw_retry_expect_completed(test, PW_PFN, &mark);
	KUNIT_EXPECT_EQ(test, (vm_fault_t)VM_FAULT_SIGBUS,
			vmf_insert_pfn(vma, pfn_base + length, pfn));

	vma = pw_lookup_vma(test, mm, mixed_base, mixed_base + length);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}
	vma_set_flags_mask(vma, mk_vma_flags(VMA_MIXEDMAP_BIT));
	pfn = page_to_pfn(pages[1]);
	mark = pw_retry_begin(PW_MIXED);
	fault = vmf_insert_mixed(vma, mixed_base, pfn);
	pw_retry_expect_fault_failed(test, PW_MIXED, &mark, fault);
	fault = vmf_insert_mixed(vma, mixed_base, pfn);
	KUNIT_EXPECT_EQ(test, (vm_fault_t)VM_FAULT_NOPAGE, fault);
	pw_expect_pfn_pte(test, mm, mixed_base, pfn);
	pw_retry_expect_completed(test, PW_MIXED, &mark);

	mark = pw_retry_begin(PW_MIXED_MKWRITE);
	fault = vmf_insert_mixed_mkwrite(vma, mixed_base + PAGE_SIZE, pfn);
	pw_retry_expect_fault_failed(test, PW_MIXED_MKWRITE, &mark, fault);
	fault = vmf_insert_mixed_mkwrite(vma, mixed_base + PAGE_SIZE, pfn);
	KUNIT_EXPECT_EQ(test, (vm_fault_t)VM_FAULT_NOPAGE, fault);
	pw_expect_pfn_pte(test, mm, mixed_base + PAGE_SIZE, pfn);
	KUNIT_EXPECT_TRUE(test,
			  pte_write(pw_read_pte(mm, mixed_base + PAGE_SIZE)));
	KUNIT_EXPECT_TRUE(test,
			  pte_dirty(pw_read_pte(mm, mixed_base + PAGE_SIZE)));
	pw_retry_expect_completed(test, PW_MIXED_MKWRITE, &mark);

	vma = pw_lookup_vma(test, mm, zero_base, zero_base + PAGE_SIZE);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}
	KUNIT_EXPECT_EQ(test, (vm_fault_t)VM_FAULT_SIGBUS,
			vmf_insert_mixed(vma, zero_base,
					 page_to_pfn(pages[2])));
	fault = vmf_insert_mixed(vma, zero_base,
				 page_to_pfn(ZERO_PAGE(zero_base)));
	KUNIT_EXPECT_EQ(test, (vm_fault_t)VM_FAULT_NOPAGE, fault);
	pw_expect_pfn_pte(test, mm, zero_base,
			  page_to_pfn(ZERO_PAGE(zero_base)));
	KUNIT_EXPECT_EQ(test, (vm_fault_t)VM_FAULT_SIGBUS,
			vmf_insert_mixed_mkwrite(vma, zero_base,
						 page_to_pfn(ZERO_PAGE(zero_base))));

	mmap_write_unlock(mm);
}

static void pw_remap_prepare_complete(struct kunit *test)
{
	static const unsigned long full_base = 0x41200000UL;
	static const unsigned long partial_base = 0x41400000UL;
	static const unsigned long rollback_base = 0x41600000UL;
	const unsigned long length = 2 * PAGE_SIZE;
	struct vm_area_desc desc = {};
	struct mmap_action action = {};
	struct vm_area_struct *vma;
	struct mm_struct *mm;
	struct pw_retry_mark mark;
	struct page *page;
	unsigned long pfn;
	u32 failures;
	int ret;

	page = pw_alloc_page(test);
	pfn = page_to_pfn(page);
	pw_map_fixed(test, full_base, length, PROT_READ | PROT_WRITE,
		     MAP_SHARED | MAP_ANONYMOUS);
	pw_map_fixed(test, partial_base, length, PROT_READ | PROT_WRITE,
		     MAP_SHARED | MAP_ANONYMOUS);
	pw_map_fixed(test, rollback_base, length, PROT_READ | PROT_WRITE,
		     MAP_SHARED | MAP_ANONYMOUS);
	mm = current->mm;
	mmap_write_lock(mm);
	rust_page_table_map_state_test_reset();

	desc.mm = mm;
	desc.start = full_base;
	desc.end = full_base + length;
	mmap_action_remap(&desc, full_base, pfn, length);
	mark = pw_retry_begin(PW_REMAP_PREPARE);
	ret = remap_pfn_range_prepare(&desc);
	pw_retry_expect_failed(test, PW_REMAP_PREPARE, &mark, ret);
	ret = remap_pfn_range_prepare(&desc);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, vma_desc_test_all_mask(&desc, VMA_REMAP_FLAGS));
	KUNIT_EXPECT_EQ(test, 0UL, desc.pgoff);
	pw_retry_expect_completed(test, PW_REMAP_PREPARE, &mark);
	desc.action.remap.size = 3 * PAGE_SIZE;
	KUNIT_EXPECT_EQ(test, -EFAULT, remap_pfn_range_prepare(&desc));

	memset(&desc, 0, sizeof(desc));
	desc.start = full_base;
	desc.end = full_base + length;
	vma_desc_set_flags(&desc, VMA_MAYWRITE_BIT);
	mmap_action_remap(&desc, full_base, pfn, length);
	KUNIT_EXPECT_EQ(test, 0, remap_pfn_range_prepare(&desc));
	KUNIT_EXPECT_EQ(test, pfn, desc.pgoff);
	mmap_action_remap(&desc, full_base, pfn, PAGE_SIZE);
	KUNIT_EXPECT_EQ(test, -EINVAL, remap_pfn_range_prepare(&desc));

	vma = pw_lookup_vma(test, mm, full_base, full_base + length);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}
	vma_set_flags_mask(vma, VMA_REMAP_FLAGS);
	action.type = MMAP_REMAP_PFN;
	action.remap.start = full_base;
	action.remap.start_pfn = pfn;
	action.remap.size = length;
	action.remap.pgprot = vma->vm_page_prot;
	mark = pw_retry_begin(PW_REMAP_COMPLETE);
	ret = remap_pfn_range_complete(vma, &action);
	pw_retry_expect_failed(test, PW_REMAP_COMPLETE, &mark, ret);
	KUNIT_EXPECT_TRUE(test, !vma->pfnmap_track_ctx);
	ret = remap_pfn_range_complete(vma, &action);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, vma->pfnmap_track_ctx);
	pw_expect_pfn_pte(test, mm, full_base, pfn);
	pw_expect_pfn_pte(test, mm, full_base + PAGE_SIZE, pfn + 1);
	pw_retry_expect_completed(test, PW_REMAP_COMPLETE, &mark);

	vma = pw_lookup_vma(test, mm, partial_base, partial_base + length);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}
	vma_set_flags_mask(vma, VMA_REMAP_FLAGS);
	action.remap.start = partial_base;
	action.remap.size = PAGE_SIZE;
	ret = remap_pfn_range_complete(vma, &action);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_FALSE(test, vma->pfnmap_track_ctx);
	pw_expect_pfn_pte(test, mm, partial_base, pfn);
	pw_expect_no_pte(test, mm, partial_base + PAGE_SIZE);

	vma = pw_lookup_vma(test, mm, rollback_base, rollback_base + length);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}
	vma_set_flags_mask(vma, VMA_REMAP_FLAGS);
	action.remap.start = rollback_base;
	action.remap.size = length;
	failures = rust_page_table_map_state_test_failures();
	rust_page_table_map_state_test_fail_remap_after(1);
	ret = remap_pfn_range_complete(vma, &action);
	KUNIT_EXPECT_EQ(test, -EACCES, ret);
	KUNIT_EXPECT_EQ(test, failures + 1,
			rust_page_table_map_state_test_failures());
	KUNIT_EXPECT_FALSE(test, vma->pfnmap_track_ctx);
	pw_expect_no_pte(test, mm, rollback_base);
	pw_expect_no_pte(test, mm, rollback_base + PAGE_SIZE);
	ret = remap_pfn_range_complete(vma, &action);
	KUNIT_EXPECT_EQ(test, 0, ret);
	pw_expect_pfn_pte(test, mm, rollback_base, pfn);
	pw_expect_pfn_pte(test, mm, rollback_base + PAGE_SIZE, pfn + 1);

	mmap_write_unlock(mm);
}

static void pw_remap_entry(struct kunit *test)
{
	static const unsigned long shared_base = 0x41800000UL;
	static const unsigned long cow_base = 0x41a00000UL;
	static const unsigned long invalid_base = 0x41c00000UL;
	const unsigned long length = 2 * PAGE_SIZE;
	struct vm_area_struct *vma;
	struct mm_struct *mm;
	struct pw_retry_mark mark;
	struct page *page;
	unsigned long pfn;
	int ret;

	page = pw_alloc_page(test);
	pfn = page_to_pfn(page);
	pw_map_fixed(test, shared_base, length, PROT_READ | PROT_WRITE,
		     MAP_SHARED | MAP_ANONYMOUS);
	pw_map_fixed(test, cow_base, length, PROT_READ | PROT_WRITE,
		     MAP_PRIVATE | MAP_ANONYMOUS);
	pw_map_fixed(test, invalid_base, length, PROT_READ | PROT_WRITE,
		     MAP_PRIVATE | MAP_ANONYMOUS);
	mm = current->mm;
	mmap_write_lock(mm);
	rust_page_table_map_state_test_reset();

	vma = pw_lookup_vma(test, mm, shared_base, shared_base + length);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}
	mark = pw_retry_begin(PW_REMAP);
	ret = remap_pfn_range(vma, shared_base, pfn, length, vma->vm_page_prot);
	pw_retry_expect_failed(test, PW_REMAP, &mark, ret);
	KUNIT_EXPECT_FALSE(test, vma_test_any(vma, VMA_PFNMAP_BIT));
	ret = remap_pfn_range(vma, shared_base, pfn, length, vma->vm_page_prot);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, vma_test_all_mask(vma, VMA_REMAP_FLAGS));
	KUNIT_EXPECT_TRUE(test, vma->pfnmap_track_ctx);
	pw_expect_pfn_pte(test, mm, shared_base, pfn);
	pw_expect_pfn_pte(test, mm, shared_base + PAGE_SIZE, pfn + 1);
	pw_retry_expect_completed(test, PW_REMAP, &mark);

	vma = pw_lookup_vma(test, mm, cow_base, cow_base + length);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}
	ret = remap_pfn_range(vma, cow_base, pfn, length, vma->vm_page_prot);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, pfn, vma->vm_pgoff);
	KUNIT_EXPECT_TRUE(test, vma_test_all_mask(vma, VMA_REMAP_FLAGS));
	pw_expect_pfn_pte(test, mm, cow_base, pfn);

	vma = pw_lookup_vma(test, mm, invalid_base, invalid_base + length);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}
	KUNIT_EXPECT_EQ(test, -EINVAL,
			remap_pfn_range(vma, invalid_base, pfn, PAGE_SIZE,
					vma->vm_page_prot));
	KUNIT_EXPECT_FALSE(test, vma_test_any(vma, VMA_PFNMAP_BIT));

	mmap_write_unlock(mm);
}

static int pw_worker_fn(void *data)
{
	struct pw_worker *worker = data;
	unsigned int iteration;

	kthread_use_mm(worker->mm);
	for (iteration = 0; iteration < PW_ITERATIONS; iteration++) {
		vm_fault_t ret;

		mmap_read_lock(worker->mm);
		ret = vmf_insert_pfn(worker->pfn_vma, worker->pfn_base,
				     worker->pfn);
		if (ret != VM_FAULT_NOPAGE) {
			worker->fault = ret;
			worker->error = -EIO;
			mmap_read_unlock(worker->mm);
			break;
		}
		ret = vmf_insert_mixed_mkwrite(worker->mixed_vma,
					       worker->mixed_base, worker->pfn);
		if (ret != VM_FAULT_NOPAGE) {
			worker->fault = ret;
			worker->error = -EIO;
			mmap_read_unlock(worker->mm);
			break;
		}
		mmap_read_unlock(worker->mm);
		cond_resched();
	}
	kthread_unuse_mm(worker->mm);
	complete(&worker->done);
	return 0;
}

static void pw_concurrent(struct kunit *test)
{
	static const unsigned long pfn_base = 0x42000000UL;
	static const unsigned long mixed_base = 0x42200000UL;
	const unsigned long length = PW_WORKERS * PAGE_SIZE;
	struct pw_worker workers[PW_WORKERS];
	struct task_struct *tasks[PW_WORKERS];
	struct page *pages[PW_WORKERS];
	struct vm_area_struct *pfn_vma;
	struct vm_area_struct *mixed_vma;
	struct mm_struct *mm;
	struct pw_retry_mark marks[2];
	unsigned long timeout;
	u32 entry;
	u32 failures;

	for (unsigned int index = 0; index < PW_WORKERS; index++)
		pages[index] = pw_alloc_page(test);
	pw_map_fixed(test, pfn_base, length, PROT_READ | PROT_WRITE,
		     MAP_SHARED | MAP_ANONYMOUS);
	pw_map_fixed(test, mixed_base, length, PROT_READ | PROT_WRITE,
		     MAP_PRIVATE | MAP_ANONYMOUS);
	mm = current->mm;
	mmap_write_lock(mm);
	pfn_vma = pw_lookup_vma(test, mm, pfn_base, pfn_base + length);
	mixed_vma = pw_lookup_vma(test, mm, mixed_base, mixed_base + length);
	if (!pfn_vma || !mixed_vma) {
		mmap_write_unlock(mm);
		return;
	}
	vma_set_flags_mask(pfn_vma, mk_vma_flags(VMA_PFNMAP_BIT));
	vma_set_flags_mask(mixed_vma, mk_vma_flags(VMA_MIXEDMAP_BIT));
	mmap_write_unlock(mm);

	rust_page_table_map_state_test_reset();
	failures = rust_page_table_map_state_test_failures();
	marks[0] = (struct pw_retry_mark){
		.entry = pw_count(PW_PFN, PW_ENTRY),
		.complete = pw_count(PW_PFN, PW_COMPLETE),
	};
	marks[1] = (struct pw_retry_mark){
		.entry = pw_count(PW_MIXED_MKWRITE, PW_ENTRY),
		.complete = pw_count(PW_MIXED_MKWRITE, PW_COMPLETE),
	};

	for (unsigned int index = 0; index < PW_WORKERS; index++) {
		workers[index].mm = mm;
		workers[index].pfn_vma = pfn_vma;
		workers[index].mixed_vma = mixed_vma;
		workers[index].pfn_base = pfn_base + index * PAGE_SIZE;
		workers[index].mixed_base = mixed_base + index * PAGE_SIZE;
		workers[index].pfn = page_to_pfn(pages[index]);
		workers[index].fault = VM_FAULT_NOPAGE;
		workers[index].error = 0;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(pw_worker_fn, &workers[index],
					   "page-map-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (unsigned int index = 0; index < PW_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&workers[index].done,
						      PW_WORK_TIMEOUT);
		KUNIT_EXPECT_GT(test, timeout, 0UL);
		KUNIT_EXPECT_EQ(test, (vm_fault_t)VM_FAULT_NOPAGE,
				workers[index].fault);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
	}

	mmap_read_lock(mm);
	for (unsigned int index = 0; index < PW_WORKERS; index++) {
		unsigned long pfn_addr = pfn_base + index * PAGE_SIZE;
		unsigned long mixed_addr = mixed_base + index * PAGE_SIZE;

		pw_expect_pfn_pte(test, mm, pfn_addr,
				  page_to_pfn(pages[index]));
		pw_expect_pfn_pte(test, mm, mixed_addr,
				  page_to_pfn(pages[index]));
	}
	mmap_read_unlock(mm);

	for (entry = 0; entry < ARRAY_SIZE(marks); entry++) {
		u32 selected = entry ? PW_MIXED_MKWRITE : PW_PFN;
		u32 calls = PW_WORKERS * PW_ITERATIONS;

		KUNIT_EXPECT_EQ(test, marks[entry].entry + calls,
				pw_count(selected, PW_ENTRY));
		KUNIT_EXPECT_EQ(test, marks[entry].complete + calls,
				pw_count(selected, PW_COMPLETE));
	}
	KUNIT_EXPECT_EQ(test, failures,
			rust_page_table_map_state_test_failures());
}

static struct kunit_case pw_test_cases[] = {
	KUNIT_CASE(pw_kernel_pages),
	KUNIT_CASE(pw_page_entries),
	KUNIT_CASE(pw_map_entries),
	KUNIT_CASE(pw_pfn_entries),
	KUNIT_CASE(pw_remap_prepare_complete),
	KUNIT_CASE(pw_remap_entry),
	KUNIT_CASE(pw_concurrent),
	{}
};

static struct kunit_suite pw_test_suite = {
	.name = "page-table-map-state",
	.test_cases = pw_test_cases,
};

kunit_test_suite(pw_test_suite);
