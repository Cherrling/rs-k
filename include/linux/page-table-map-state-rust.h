/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_PAGE_TABLE_MAP_STATE_RUST_H
#define _LINUX_PAGE_TABLE_MAP_STATE_RUST_H

#include <linux/mm.h>
#include <linux/pgtable.h>
#include <linux/types.h>

#ifdef CONFIG_RUST_PAGE_TABLE_MAP_STATE

struct rust_page_table_map_pte_map {
	pte_t *pte;
	/* protects the mapped PTE page with its mapping */
	spinlock_t *ptl;
};

struct rust_page_table_map_remap_action {
	unsigned long start;
	unsigned long pfn;
	unsigned long size;
	pgprot_t prot;
};

struct rust_page_table_map_kernel_pages {
	unsigned long start;
	struct page **pages;
	unsigned long nr_pages;
};

int remap_pfn_range_prepare(struct vm_area_desc *desc);
int remap_pfn_range_complete(struct vm_area_struct *vma,
			     struct mmap_action *action);

unsigned long
rust_helper_page_table_map_vma_start(const struct vm_area_struct *vma);
unsigned long
rust_helper_page_table_map_vma_end(const struct vm_area_struct *vma);
struct mm_struct *
rust_helper_page_table_map_vma_mm(const struct vm_area_struct *vma);
struct vm_area_struct *
rust_helper_page_table_map_vmf_vma(const struct vm_fault *vmf);
unsigned long
rust_helper_page_table_map_vmf_address(const struct vm_fault *vmf);
unsigned long
rust_helper_page_table_map_vma_pages(const struct vm_area_struct *vma);
unsigned long
rust_helper_page_table_map_vma_start_pgoff(const struct vm_area_struct *vma);
pgprot_t
rust_helper_page_table_map_vma_page_prot(const struct vm_area_struct *vma);
bool rust_helper_page_table_map_vma_is_pfnmap(const struct vm_area_struct *vma);
bool
rust_helper_page_table_map_vma_is_mixedmap(const struct vm_area_struct *vma);
bool rust_helper_page_table_map_vma_is_cow(const struct vm_area_struct *vma);
bool rust_helper_page_table_map_vma_is_io(const struct vm_area_struct *vma);
bool rust_helper_page_table_map_vma_is_fsdax(const struct vm_area_struct *vma);
bool
rust_helper_page_table_map_vma_has_write_or_maywrite(const struct vm_area_struct *vma);
bool
rust_helper_page_table_map_vma_has_pfn_mkwrite(const struct vm_area_struct *vma);
void rust_helper_page_table_map_vma_set_mixedmap(struct vm_area_struct *vma);
void rust_helper_page_table_map_vma_set_remap_flags(struct vm_area_struct *vma);
void rust_helper_page_table_map_vma_set_pgoff(struct vm_area_struct *vma,
					      unsigned long pgoff);
bool rust_helper_page_table_map_range_in_vma(const struct vm_area_struct *vma,
					     unsigned long start,
					     unsigned long end);
struct pfnmap_track_ctx *
rust_helper_page_table_map_vma_track_ctx(const struct vm_area_struct *vma);
void rust_helper_page_table_map_vma_set_track_ctx(struct vm_area_struct *vma,
						  struct pfnmap_track_ctx *ctx);

unsigned long
rust_helper_page_table_map_desc_start(const struct vm_area_desc *desc);
unsigned long
rust_helper_page_table_map_desc_end(const struct vm_area_desc *desc);
struct mm_struct *
rust_helper_page_table_map_desc_mm(const struct vm_area_desc *desc);
bool rust_helper_page_table_map_desc_is_pfnmap(const struct vm_area_desc *desc);
bool
rust_helper_page_table_map_desc_is_mixedmap(const struct vm_area_desc *desc);
bool rust_helper_page_table_map_desc_is_cow(const struct vm_area_desc *desc);
void rust_helper_page_table_map_desc_set_mixedmap(struct vm_area_desc *desc);
void rust_helper_page_table_map_desc_set_remap_flags(struct vm_area_desc *desc);
void rust_helper_page_table_map_desc_set_pgoff(struct vm_area_desc *desc,
					       unsigned long pgoff);
bool rust_helper_page_table_map_range_in_desc(const struct vm_area_desc *desc,
					      unsigned long start,
					      unsigned long end);
void
rust_helper_page_table_map_remap_action(const struct vm_area_desc *desc,
					struct rust_page_table_map_remap_action *action);
void
rust_helper_page_table_map_kernel_pages_action(const struct vm_area_desc *desc,
					       struct rust_page_table_map_kernel_pages *action);
bool rust_helper_page_table_map_mm_forbids_zeropage(const struct mm_struct *mm);

struct folio *rust_helper_page_table_map_page_folio(struct page *page);
int rust_helper_page_table_map_folio_ref_count(struct folio *folio);
bool rust_helper_page_table_map_is_zero_folio(const struct folio *folio);
bool rust_helper_page_table_map_folio_test_anon(const struct folio *folio);
bool rust_helper_page_table_map_page_has_type(const struct page *page);
void rust_helper_page_table_map_flush_dcache_folio(struct folio *folio);
void rust_helper_page_table_map_folio_get(struct folio *folio);
unsigned long rust_helper_page_table_map_page_to_pfn(struct page *page);
struct page *rust_helper_page_table_map_pfn_to_page(unsigned long pfn);
bool rust_helper_page_table_map_pfn_valid(unsigned long pfn);
bool rust_helper_page_table_map_is_zero_pfn(unsigned long pfn);
bool rust_helper_page_table_map_pfn_modify_allowed(unsigned long pfn,
						   pgprot_t prot);
pte_t rust_helper_page_table_map_mk_pte(struct page *page, pgprot_t prot);
int rust_helper_page_table_map_mm_counter_file(struct folio *folio);
void rust_helper_page_table_map_inc_mm_counter(struct mm_struct *mm,
					       int counter);
void
rust_helper_page_table_map_folio_add_file_rmap_pte(struct folio *folio,
						   struct page *page,
						   struct vm_area_struct *vma);

pgd_t *rust_helper_page_table_map_pgd_offset(struct mm_struct *mm,
					     unsigned long addr);
unsigned long rust_helper_page_table_map_pgd_addr_end(unsigned long addr,
						      unsigned long end);
p4d_t *rust_helper_page_table_map_p4d_alloc(struct mm_struct *mm, pgd_t *pgd,
					    unsigned long addr);
unsigned long rust_helper_page_table_map_p4d_addr_end(unsigned long addr,
						      unsigned long end);
pud_t *rust_helper_page_table_map_pud_alloc(struct mm_struct *mm, p4d_t *p4d,
					    unsigned long addr);
unsigned long rust_helper_page_table_map_pud_addr_end(unsigned long addr,
						      unsigned long end);
pmd_t *rust_helper_page_table_map_pmd_alloc(struct mm_struct *mm, pud_t *pud,
					    unsigned long addr);
unsigned long rust_helper_page_table_map_pmd_addr_end(unsigned long addr,
						      unsigned long end);
bool rust_helper_page_table_map_pmd_trans_huge(const pmd_t *pmd);
bool rust_helper_page_table_map_ensure_pte(struct mm_struct *mm, pmd_t *pmd);
struct rust_page_table_map_pte_map
rust_helper_page_table_map_pte_alloc_map_lock(struct mm_struct *mm, pmd_t *pmd,
					      unsigned long addr);
struct rust_page_table_map_pte_map
rust_helper_page_table_map_pte_offset_map_lock(struct mm_struct *mm, pmd_t *pmd,
					       unsigned long addr);
void
rust_helper_page_table_map_pte_unmap_unlock(struct rust_page_table_map_pte_map *map);
unsigned long rust_helper_page_table_map_pte_index(unsigned long addr);
unsigned long rust_helper_page_table_map_ptrs_per_pte(void);
pte_t rust_helper_page_table_map_ptep_get(const pte_t *pte);
bool rust_helper_page_table_map_pte_none(pte_t pte);
unsigned long rust_helper_page_table_map_pte_pfn(pte_t pte);
void rust_helper_page_table_map_set_pte_at(struct mm_struct *mm,
					   unsigned long addr, pte_t *pte,
					   pte_t value);
int rust_helper_page_table_map_ptep_set_access_flags(struct vm_area_struct *vma,
						     unsigned long addr,
						     pte_t *pte, pte_t value,
						     int dirty);
void rust_helper_page_table_map_update_mmu_cache(struct vm_area_struct *vma,
						 unsigned long addr,
						 pte_t *pte);
pte_t rust_helper_page_table_map_pte_mkspecial(pte_t pte);
pte_t rust_helper_page_table_map_pfn_pte(unsigned long pfn, pgprot_t prot);
pte_t rust_helper_page_table_map_pte_mkyoung(pte_t pte);
pte_t rust_helper_page_table_map_maybe_mkwrite(pte_t pte,
					       struct vm_area_struct *vma);
pte_t rust_helper_page_table_map_pte_mkdirty(pte_t pte);
void rust_helper_page_table_map_lazy_mmu_mode_enable(void);
void rust_helper_page_table_map_lazy_mmu_mode_disable(void);
void rust_helper_page_table_map_flush_cache_range(struct vm_area_struct *vma,
						  unsigned long start,
						  unsigned long end);
void rust_helper_page_table_map_zap_vma_range(struct vm_area_struct *vma,
					      unsigned long start,
					      unsigned long size);
bool rust_helper_page_table_map_pte_special_supported(void);

int rust_helper_page_table_map_pfnmap_track(unsigned long pfn,
					    unsigned long size, pgprot_t *prot);
int rust_helper_page_table_map_pfnmap_setup_cachemode(unsigned long pfn,
						      unsigned long size,
						      pgprot_t *prot);
void rust_helper_page_table_map_pfnmap_setup_cachemode_pfn(unsigned long pfn,
							   pgprot_t *prot);
void rust_helper_page_table_map_pfnmap_untrack(unsigned long pfn,
					       unsigned long size);
struct pfnmap_track_ctx *rust_helper_page_table_map_track_ctx_alloc(void);
void rust_helper_page_table_map_track_ctx_init(struct pfnmap_track_ctx *ctx,
					       unsigned long pfn,
					       unsigned long size);
void rust_helper_page_table_map_track_ctx_put(struct pfnmap_track_ctx *ctx);
unsigned long rust_helper_page_table_map_page_align(unsigned long size);

bool rust_helper_page_table_map_mmap_read_trylock(struct mm_struct *mm);
bool rust_helper_page_table_map_warn_on_once(bool condition);
void rust_helper_page_table_map_vm_warn_on_once(bool condition);
void rust_helper_page_table_map_bug_on(bool condition);
bool
rust_helper_page_table_map_vma_has_remap_flags(const struct vm_area_struct *vma);

#ifdef CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST

#define RUST_PAGE_TABLE_MAP_STATE_ENTRY_KERNEL_PREPARE 1
#define RUST_PAGE_TABLE_MAP_STATE_ENTRY_KERNEL_COMPLETE 2
#define RUST_PAGE_TABLE_MAP_STATE_ENTRY_PAGE 3
#define RUST_PAGE_TABLE_MAP_STATE_ENTRY_PAGES 4
#define RUST_PAGE_TABLE_MAP_STATE_ENTRY_MAP 5
#define RUST_PAGE_TABLE_MAP_STATE_ENTRY_MAP_ZERO 6
#define RUST_PAGE_TABLE_MAP_STATE_ENTRY_PFN_PROT 7
#define RUST_PAGE_TABLE_MAP_STATE_ENTRY_PFN 8
#define RUST_PAGE_TABLE_MAP_STATE_ENTRY_PAGE_MKWRITE 9
#define RUST_PAGE_TABLE_MAP_STATE_ENTRY_MIXED 10
#define RUST_PAGE_TABLE_MAP_STATE_ENTRY_MIXED_MKWRITE 11
#define RUST_PAGE_TABLE_MAP_STATE_ENTRY_REMAP_PREPARE 12
#define RUST_PAGE_TABLE_MAP_STATE_ENTRY_REMAP_COMPLETE 13
#define RUST_PAGE_TABLE_MAP_STATE_ENTRY_REMAP 14

#define RUST_PAGE_TABLE_MAP_STATE_STAGE_ENTRY 0
#define RUST_PAGE_TABLE_MAP_STATE_STAGE_COMPLETE 1

void rust_page_table_map_state_test_reset(void);
void rust_page_table_map_state_test_fail_next(u32 entry);
void rust_page_table_map_state_test_fail_remap_after(u32 count);
u32 rust_page_table_map_state_test_failures(void);
u32 rust_page_table_map_state_test_count(u32 entry, u32 stage);

#endif /* CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_PAGE_TABLE_MAP_STATE */

#endif /* _LINUX_PAGE_TABLE_MAP_STATE_RUST_H */
