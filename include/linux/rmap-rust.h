/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_RMAP_RUST_H
#define _LINUX_RMAP_RUST_H

#include <linux/rmap.h>

struct anon_vma;
struct folio;
struct page;
struct vm_area_struct;

#define RUST_RMAP_TEST_FAIL_ADD_ANON	0
#define RUST_RMAP_TEST_FAIL_ADD_NEW	1
#define RUST_RMAP_TEST_FAIL_ADD_FILE	2
#define RUST_RMAP_TEST_FAIL_REMOVE_PTE	3
#define RUST_RMAP_TEST_FAIL_REMOVE_PMD	4
#define RUST_RMAP_TEST_FAIL_REMOVE_PUD	5
#define RUST_RMAP_TEST_FAIL_MOVE	6
#define RUST_RMAP_TEST_STAGE_COUNT	7

#ifdef CONFIG_RUST_RMAP_MAP_UNMAP

#define RUST_RMAP_LEVEL_PTE	0
#define RUST_RMAP_LEVEL_PMD	1
#define RUST_RMAP_LEVEL_PUD	2
#define RUST_RMAP_ENTIRELY_MAPPED	0x800000
#define RUST_RMAP_PAGES_MAPPED		(RUST_RMAP_ENTIRELY_MAPPED - 1)
#define RUST_RMAP_EXCLUSIVE		0x1

void folio_move_anon_rmap(struct folio *folio, struct vm_area_struct *vma);
void folio_add_anon_rmap_ptes(struct folio *folio, struct page *page,
			      int nr_pages, struct vm_area_struct *vma,
			      unsigned long address, rmap_t flags);
void folio_add_anon_rmap_pmd(struct folio *folio, struct page *page,
			     struct vm_area_struct *vma, unsigned long address,
			     rmap_t flags);
void folio_add_new_anon_rmap(struct folio *folio, struct vm_area_struct *vma,
			     unsigned long address, rmap_t flags);
void folio_add_file_rmap_ptes(struct folio *folio, struct page *page,
			      int nr_pages, struct vm_area_struct *vma);
void folio_add_file_rmap_pmd(struct folio *folio, struct page *page,
			     struct vm_area_struct *vma);
void folio_add_file_rmap_pud(struct folio *folio, struct page *page,
			     struct vm_area_struct *vma);
void folio_remove_rmap_ptes(struct folio *folio, struct page *page,
			    int nr_pages, struct vm_area_struct *vma);
void folio_remove_rmap_pmd(struct folio *folio, struct page *page,
			   struct vm_area_struct *vma);
void folio_remove_rmap_pud(struct folio *folio, struct page *page,
			   struct vm_area_struct *vma);

void rust_helper_rmap_sanity_check(struct folio *folio, struct page *page,
				   int nr_pages, int level);
bool rust_helper_rmap_folio_test_large(struct folio *folio);
bool rust_helper_rmap_folio_test_anon(struct folio *folio);
bool rust_helper_rmap_folio_test_swapbacked(struct folio *folio);
bool rust_helper_rmap_folio_test_ksm(struct folio *folio);
bool rust_helper_rmap_folio_test_hugetlb(struct folio *folio);
bool rust_helper_rmap_folio_test_pmd_mappable(struct folio *folio);
bool rust_helper_rmap_folio_test_partially_mapped(struct folio *folio);
bool rust_helper_rmap_folio_is_device_private(struct folio *folio);
bool rust_helper_rmap_folio_test_locked(struct folio *folio);
unsigned int rust_helper_rmap_folio_nr_pages(struct folio *folio);
unsigned int rust_helper_rmap_folio_large_nr_pages(struct folio *folio);
unsigned int rust_helper_rmap_folio_order(struct folio *folio);
unsigned int rust_helper_rmap_hpage_pmd_nr(void);
unsigned int rust_helper_rmap_hpage_pud_nr(void);

struct anon_vma *rust_helper_rmap_vma_anon_vma(struct vm_area_struct *vma);
struct anon_vma *rust_helper_rmap_anon_vma_root(struct anon_vma *anon_vma);
unsigned long rust_helper_rmap_vma_flags(struct vm_area_struct *vma);
bool rust_helper_rmap_vma_droppable(struct vm_area_struct *vma);
unsigned long
rust_helper_rmap_linear_anon_index(struct vm_area_struct *vma,
				   unsigned long address);
void rust_helper_rmap_store_anon_mapping(struct folio *folio,
					 struct anon_vma *anon_vma);
void rust_helper_rmap_set_folio_index(struct folio *folio,
				      unsigned long index);
void rust_helper_rmap_move_anon_sanity(struct folio *folio,
				       struct vm_area_struct *vma);
void rust_helper_rmap_set_swapbacked(struct folio *folio);

struct page *rust_helper_rmap_folio_page(struct folio *folio,
					 unsigned int index);
bool rust_helper_rmap_page_mapcount_inc_and_test(struct page *page);
int rust_helper_rmap_page_mapcount_add_negative(struct page *page);
void rust_helper_rmap_page_mapcount_set_zero(struct page *page);
void rust_helper_rmap_page_set_anon_exclusive(struct page *page);
bool rust_helper_rmap_page_test_anon_exclusive(struct page *page);

bool rust_helper_rmap_folio_mapcount_inc_and_test(struct folio *folio);
int rust_helper_rmap_folio_mapcount_add_negative(struct folio *folio);
void rust_helper_rmap_folio_mapcount_set_zero(struct folio *folio);
bool rust_helper_rmap_entire_mapcount_inc_and_test(struct folio *folio);
int rust_helper_rmap_entire_mapcount_add_negative(struct folio *folio);
void rust_helper_rmap_mapped_set(struct folio *folio, int value);
int rust_helper_rmap_mapped_read(struct folio *folio);
int rust_helper_rmap_mapped_add_return(struct folio *folio, int value);
int rust_helper_rmap_mapped_sub_return(struct folio *folio, int value);
int rust_helper_rmap_entire_mapcount_read(struct folio *folio);
void rust_helper_rmap_entire_mapcount_set(struct folio *folio, int value);

int rust_helper_rmap_large_add_return(struct folio *folio, int value,
				      struct vm_area_struct *vma);
void rust_helper_rmap_large_add(struct folio *folio, int value,
				struct vm_area_struct *vma);
int rust_helper_rmap_large_sub_return(struct folio *folio, int value,
				      struct vm_area_struct *vma);
void rust_helper_rmap_large_sub(struct folio *folio, int value,
				struct vm_area_struct *vma);
void rust_helper_rmap_large_set(struct folio *folio, int value,
				struct vm_area_struct *vma);
int rust_helper_rmap_large_read(struct folio *folio);

void rust_helper_rmap_check_anon(struct folio *folio, struct page *page,
				 struct vm_area_struct *vma,
				 unsigned long address);
void rust_helper_rmap_warn_non_anon(struct folio *folio);
void rust_helper_rmap_warn_anon(struct folio *folio);
void rust_helper_rmap_warn_hugetlb(struct folio *folio);
void rust_helper_rmap_warn_unlocked(struct folio *folio);
void rust_helper_rmap_validate_anon_exclusive(struct folio *folio,
					      struct page *page,
					      int nr_pages);
void rust_helper_rmap_warn_anon_pud(void);
void rust_helper_rmap_validate_new_address(struct folio *folio,
					   struct vm_area_struct *vma,
					   unsigned long address,
					   int nr_pages);
void rust_helper_rmap_mod_stat(struct folio *folio, int nr,
			       int nr_pmdmapped);
void rust_helper_rmap_mlock_vma_folio(struct folio *folio,
				      struct vm_area_struct *vma);
void rust_helper_rmap_munlock_vma_folio(struct folio *folio,
					struct vm_area_struct *vma);
void rust_helper_rmap_deferred_split_folio(struct folio *folio);
void rust_helper_rmap_mod_mthp_stat(struct folio *folio);
void rust_helper_rmap_warn_thp_disabled(void);

#ifdef CONFIG_RMAP_MAP_UNMAP_KUNIT_TEST
int rust_helper_rmap_test_failure(unsigned int stage);
void rust_helper_rmap_test_fail_next(unsigned int stage);
int rust_helper_rmap_test_page_mapcount(struct page *page);
int rust_helper_rmap_test_folio_mapcount(struct folio *folio);
int rust_helper_rmap_test_large_mapcount(struct folio *folio);
void rust_rmap_map_unmap_test_reset(void);
unsigned int rust_rmap_map_unmap_test_count(unsigned int stage);
unsigned int rust_rmap_map_unmap_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_RMAP_MAP_UNMAP */

#endif /* _LINUX_RMAP_RUST_H */
