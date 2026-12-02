/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_ANON_PAGE_FAULT_RUST_H
#define _LINUX_ANON_PAGE_FAULT_RUST_H

#include <linux/mm_types.h>
#include <linux/types.h>

struct folio;
struct vm_fault;

#define RUST_ANON_FAULT_FLAG_WRITE		0x0001U
#define RUST_ANON_FAULT_FLAG_VMA_LOCK		0x1000U
#define RUST_ANON_FAULT_VM_SHARED		0x0008U
#define RUST_ANON_FAULT_VM_FAULT_OOM		0x00000001U
#define RUST_ANON_FAULT_VM_FAULT_SIGBUS		0x00000002U
#define RUST_ANON_FAULT_VM_FAULT_RETRY		0x00000400U

#define RUST_ANON_FAULT_TEST_SHARED		0
#define RUST_ANON_FAULT_TEST_PTE_ALLOC		1
#define RUST_ANON_FAULT_TEST_ZERO_LOCK		2
#define RUST_ANON_FAULT_TEST_ZERO_CHANGED	3
#define RUST_ANON_FAULT_TEST_ZERO_STABLE	4
#define RUST_ANON_FAULT_TEST_ZERO_UFFD		5
#define RUST_ANON_FAULT_TEST_ANON_PREPARE	6
#define RUST_ANON_FAULT_TEST_ALLOC		7
#define RUST_ANON_FAULT_TEST_MAP_LOCK		8
#define RUST_ANON_FAULT_TEST_MAP_CHANGED	9
#define RUST_ANON_FAULT_TEST_MAP_STABLE		10
#define RUST_ANON_FAULT_TEST_MAP_UFFD		11
#define RUST_ANON_FAULT_TEST_MAP_PUBLISH	12
#define RUST_ANON_FAULT_TEST_PREPARE_VMA	13
#define RUST_ANON_FAULT_TEST_PREPARE_LOCK	14
#define RUST_ANON_FAULT_TEST_STAGE_COUNT	15

#ifdef CONFIG_RUST_ANON_PAGE_FAULT

vm_fault_t __vmf_anon_prepare(struct vm_fault *vmf);
vm_fault_t do_anonymous_page(struct vm_fault *vmf);

struct vm_area_struct *rust_helper_anon_fault_vma(struct vm_fault *vmf);
unsigned int rust_helper_anon_fault_flags(struct vm_fault *vmf);
unsigned long rust_helper_anon_fault_address(struct vm_fault *vmf);
struct anon_vma *rust_helper_anon_fault_vma_anon_vma(
		struct vm_area_struct *vma);
struct mm_struct *rust_helper_anon_fault_vma_mm(
		struct vm_area_struct *vma);
unsigned long rust_helper_anon_fault_vma_flags(struct vm_area_struct *vma);
void rust_helper_anon_fault_mmap_unlock(struct vm_area_struct *vma);
bool rust_helper_anon_fault_anon_vma_prepare(struct vm_area_struct *vma);

bool rust_helper_anon_fault_pte_alloc(struct vm_fault *vmf);
bool rust_helper_anon_fault_zero_page_forbidden(struct vm_fault *vmf);
bool rust_helper_anon_fault_lock_pte(struct vm_fault *vmf,
				     unsigned long address);
bool rust_helper_anon_fault_pte_changed(struct vm_fault *vmf);
bool rust_helper_anon_fault_range_changed(struct vm_fault *vmf,
					  unsigned int nr_pages);
void rust_helper_anon_fault_update_tlb(struct vm_fault *vmf,
				       unsigned long address);
void rust_helper_anon_fault_update_tlb_range(struct vm_fault *vmf,
					     unsigned long address,
					     unsigned int nr_pages);
vm_fault_t rust_helper_anon_fault_stable(struct vm_fault *vmf);
bool rust_helper_anon_fault_userfault_missing(struct vm_fault *vmf);
vm_fault_t rust_helper_anon_fault_handle_missing(struct vm_fault *vmf);
bool rust_helper_anon_fault_orig_pte_uffd_wp(struct vm_fault *vmf);
void rust_helper_anon_fault_set_zero_pte(struct vm_fault *vmf,
					 unsigned long address, bool uffd_wp);
void rust_helper_anon_fault_unlock(struct vm_fault *vmf);

vm_fault_t rust_helper_anon_fault_prepare(struct vm_fault *vmf);
struct folio *rust_helper_anon_fault_alloc(struct vm_fault *vmf);
bool rust_helper_anon_fault_alloc_retry(struct folio *folio);
unsigned int rust_helper_anon_fault_nr_pages(struct folio *folio);
unsigned long rust_helper_anon_fault_align(unsigned long address,
					   unsigned int nr_pages);
void rust_helper_anon_fault_mark_uptodate(struct folio *folio);
void rust_helper_anon_fault_map_ref(struct folio *folio);
void rust_helper_anon_fault_map_rmap(struct folio *folio,
				     struct vm_area_struct *vma,
				     unsigned long address);
void rust_helper_anon_fault_map_lru(struct folio *folio,
				    struct vm_area_struct *vma);
void rust_helper_anon_fault_publish_pte(struct vm_fault *vmf,
					struct folio *folio,
					unsigned long address, bool uffd_wp);
void rust_helper_anon_fault_account_map(struct vm_fault *vmf,
					struct folio *folio);
void rust_helper_anon_fault_folio_put(struct folio *folio);

#ifdef CONFIG_ANON_PAGE_FAULT_KUNIT_TEST
int rust_helper_anon_fault_test_failure(unsigned int stage);
void rust_helper_anon_fault_test_fail_next(unsigned int stage);
void rust_helper_anon_fault_test_reset(void);
#ifdef CONFIG_USERFAULTFD
int rust_helper_anon_fault_test_userfaultfd_setup(unsigned long start,
						  unsigned long end);
#endif
void rust_anon_page_fault_test_reset(void);
unsigned int rust_anon_page_fault_test_count(unsigned int stage);
unsigned int rust_anon_page_fault_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_ANON_PAGE_FAULT */

#endif /* _LINUX_ANON_PAGE_FAULT_RUST_H */
