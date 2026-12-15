/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_PAGE_TABLE_WALK_STATE_RUST_H
#define _LINUX_PAGE_TABLE_WALK_STATE_RUST_H

#include <linux/mm.h>
#include <linux/pagewalk.h>
#include <linux/types.h>

#ifdef CONFIG_RUST_PAGE_TABLE_WALK_STATE

struct rust_page_table_walk_pte_map {
	pte_t *pte;
	/* protects the mapped PTE page with the mapping */
	spinlock_t *ptl;
};

int walk_page_range_mm_unsafe(struct mm_struct *mm, unsigned long start,
			      unsigned long end, const struct mm_walk_ops *ops,
			      void *private);
int walk_page_range(struct mm_struct *mm, unsigned long start,
		    unsigned long end, const struct mm_walk_ops *ops,
		    void *private);
int walk_kernel_page_table_range(unsigned long start, unsigned long end,
				 const struct mm_walk_ops *ops, pgd_t *pgd,
				 void *private);
int walk_kernel_page_table_range_lockless(unsigned long start,
					  unsigned long end,
					  const struct mm_walk_ops *ops,
					  pgd_t *pgd, void *private);
int walk_page_range_debug(struct mm_struct *mm, unsigned long start,
			  unsigned long end, const struct mm_walk_ops *ops,
			  pgd_t *pgd, void *private);
int walk_page_range_vma_unsafe(struct vm_area_struct *vma, unsigned long start,
			       unsigned long end, const struct mm_walk_ops *ops,
			       void *private);
int walk_page_range_vma(struct vm_area_struct *vma, unsigned long start,
			unsigned long end, const struct mm_walk_ops *ops,
			void *private);
int walk_page_vma(struct vm_area_struct *vma, const struct mm_walk_ops *ops,
		  void *private);
int walk_page_mapping(struct address_space *mapping, pgoff_t first_index,
		      pgoff_t nr, const struct mm_walk_ops *ops, void *private);

int rust_helper_page_table_walk_real_depth(int depth);
unsigned long rust_helper_page_table_walk_pgd_addr_end(unsigned long addr,
						       unsigned long end);
unsigned long rust_helper_page_table_walk_p4d_addr_end(unsigned long addr,
						       unsigned long end);
unsigned long rust_helper_page_table_walk_pud_addr_end(unsigned long addr,
						       unsigned long end);
unsigned long rust_helper_page_table_walk_pmd_addr_end(unsigned long addr,
						       unsigned long end);
bool rust_helper_page_table_walk_is_kernel_addr(unsigned long addr);
bool rust_helper_page_table_walk_is_pfnmap(const struct vm_area_struct *vma);
bool
rust_helper_page_table_walk_is_vm_hugetlb_page(const struct vm_area_struct *vma);
struct mm_struct *
rust_helper_page_table_walk_vma_mm(const struct vm_area_struct *vma);
unsigned long
rust_helper_page_table_walk_vma_start(const struct vm_area_struct *vma);
unsigned long
rust_helper_page_table_walk_vma_end(const struct vm_area_struct *vma);
unsigned long
rust_helper_page_table_walk_vma_pgoff(const struct vm_area_struct *vma);

pgd_t *rust_helper_page_table_walk_pgd_offset(struct mm_struct *mm,
					      unsigned long addr);
pgd_t *rust_helper_page_table_walk_pgd_from_root(pgd_t *pgd,
						 unsigned long addr);
p4d_t *rust_helper_page_table_walk_p4d_offset(pgd_t *pgd, unsigned long addr);
pud_t *rust_helper_page_table_walk_pud_offset(p4d_t *p4d, unsigned long addr);
pmd_t *rust_helper_page_table_walk_pmd_offset(pud_t *pud, unsigned long addr);

bool rust_helper_page_table_walk_pgd_none_or_clear_bad(pgd_t *pgd);
bool rust_helper_page_table_walk_p4d_none_or_clear_bad(p4d_t *p4d);
bool rust_helper_page_table_walk_pud_none(const pud_t *pud);
bool rust_helper_page_table_walk_pud_present(const pud_t *pud);
bool rust_helper_page_table_walk_pud_leaf(const pud_t *pud);
bool rust_helper_page_table_walk_pud_trans_huge(const pud_t *pud);
bool rust_helper_page_table_walk_pud_points_to_table(const pud_t *pud);
bool rust_helper_page_table_walk_pmd_none(const pmd_t *pmd);
bool rust_helper_page_table_walk_pmd_present(const pmd_t *pmd);
bool rust_helper_page_table_walk_pmd_trans_huge(const pmd_t *pmd);
bool rust_helper_page_table_walk_pmd_leaf(const pmd_t *pmd);
bool rust_helper_page_table_walk_pte_slot_empty(pte_t *pte);

int rust_helper_page_table_walk_alloc_p4d(struct mm_struct *mm, pgd_t *pgd,
					  unsigned long addr);
int rust_helper_page_table_walk_alloc_pud(struct mm_struct *mm, p4d_t *p4d,
					  unsigned long addr);
int rust_helper_page_table_walk_alloc_pmd(struct mm_struct *mm, pud_t *pud,
					  unsigned long addr);
int rust_helper_page_table_walk_alloc_pte(struct mm_struct *mm, pmd_t *pmd);
void rust_helper_page_table_walk_split_huge_pud(struct vm_area_struct *vma,
						pud_t *pud, unsigned long addr);
void rust_helper_page_table_walk_split_huge_pmd(struct vm_area_struct *vma,
						pmd_t *pmd, unsigned long addr);

pte_t *rust_helper_page_table_walk_pte_offset_kernel(const pmd_t *pmd,
						     unsigned long addr);
pte_t *rust_helper_page_table_walk_pte_offset_map(const pmd_t *pmd,
						  unsigned long addr);
struct rust_page_table_walk_pte_map
rust_helper_page_table_walk_pte_offset_map_lock(struct mm_struct *mm,
						const pmd_t *pmd,
						unsigned long addr);
void rust_helper_page_table_walk_pte_unmap(pte_t *pte);
void rust_helper_page_table_walk_pte_unmap_unlock(pte_t *pte, spinlock_t *ptl);
void rust_helper_page_table_walk_set_pte_at(struct mm_struct *mm,
					    unsigned long addr, pte_t *pte,
					    pte_t value);
bool rust_helper_page_table_walk_warn_on_no_vma(bool no_vma);
void rust_helper_page_table_walk_update_mmu_cache(struct vm_area_struct *vma,
						  unsigned long addr,
						  pte_t *pte);

void rust_helper_page_table_walk_mmap_assert_locked(struct mm_struct *mm);
void rust_helper_page_table_walk_mmap_assert_write_locked(struct mm_struct *mm);
void rust_helper_page_table_walk_vma_start_write(struct vm_area_struct *vma);
void
rust_helper_page_table_walk_vma_assert_write_locked(struct vm_area_struct *vma);
void rust_helper_page_table_walk_vma_assert_locked(struct vm_area_struct *vma);
void
rust_helper_page_table_walk_mapping_assert_locked(struct address_space *mapping);

#ifdef CONFIG_HUGETLB_PAGE
void
rust_helper_page_table_walk_hugetlb_vma_lock_read(struct vm_area_struct *vma);
void
rust_helper_page_table_walk_hugetlb_vma_unlock_read(struct vm_area_struct *vma);
unsigned long
rust_helper_page_table_walk_hugetlb_vma_mask(const struct vm_area_struct *vma);
unsigned long
rust_helper_page_table_walk_hugetlb_vma_size(const struct vm_area_struct *vma);
pte_t *rust_helper_page_table_walk_hugetlb_walk(struct vm_area_struct *vma,
						unsigned long addr,
						unsigned long size);
#endif /* CONFIG_HUGETLB_PAGE */

#ifdef CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST

#define RUST_PAGE_TABLE_WALK_STATE_ENTRY_RANGE_UNSAFE 1
#define RUST_PAGE_TABLE_WALK_STATE_ENTRY_RANGE 2
#define RUST_PAGE_TABLE_WALK_STATE_ENTRY_KERNEL 3
#define RUST_PAGE_TABLE_WALK_STATE_ENTRY_KERNEL_LOCKLESS 4
#define RUST_PAGE_TABLE_WALK_STATE_ENTRY_RANGE_DEBUG 5
#define RUST_PAGE_TABLE_WALK_STATE_ENTRY_VMA_RANGE_UNSAFE 6
#define RUST_PAGE_TABLE_WALK_STATE_ENTRY_VMA_RANGE 7
#define RUST_PAGE_TABLE_WALK_STATE_ENTRY_VMA 8
#define RUST_PAGE_TABLE_WALK_STATE_ENTRY_MAPPING 9

#define RUST_PAGE_TABLE_WALK_STATE_STAGE_ENTRY 0
#define RUST_PAGE_TABLE_WALK_STATE_STAGE_COMPLETE 1

void rust_page_table_walk_state_test_reset(void);
void rust_page_table_walk_state_test_fail_next(u32 entry);
u32 rust_page_table_walk_state_test_failures(void);
u32 rust_page_table_walk_state_test_count(u32 entry, u32 stage);

#endif /* CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_PAGE_TABLE_WALK_STATE */

#endif /* _LINUX_PAGE_TABLE_WALK_STATE_RUST_H */
