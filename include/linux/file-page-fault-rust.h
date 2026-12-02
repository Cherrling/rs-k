/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_FILE_PAGE_FAULT_RUST_H
#define _LINUX_FILE_PAGE_FAULT_RUST_H

#include <linux/mm_types.h>
#include <linux/types.h>

struct address_space;
struct file;
struct folio;
struct page;
struct vm_area_struct;
struct vm_fault;

#define RUST_FILE_FAULT_FLAG_WRITE 0x0001U
#define RUST_FILE_FAULT_VM_SHARED 0x0008U
#define RUST_FILE_FAULT_VM_FAULT_OOM 0x00000001U
#define RUST_FILE_FAULT_VM_FAULT_SIGBUS 0x00000002U
#define RUST_FILE_FAULT_VM_FAULT_HWPOISON 0x00000010U
#define RUST_FILE_FAULT_VM_FAULT_NOPAGE 0x00000100U
#define RUST_FILE_FAULT_VM_FAULT_RETRY 0x00000400U
#define RUST_FILE_FAULT_VM_FAULT_FALLBACK 0x00000800U
#define RUST_FILE_FAULT_VM_FAULT_DONE_COW 0x00001000U
#define RUST_FILE_FAULT_VM_FAULT_ERROR 0x00000873U

#define RUST_FILE_FAULT_TEST_MISSING_OPS 0
#define RUST_FILE_FAULT_TEST_READ_AROUND 1
#define RUST_FILE_FAULT_TEST_READ_CAN_CALL 2
#define RUST_FILE_FAULT_TEST_READ_DO_FAULT 3
#define RUST_FILE_FAULT_TEST_COW_CAN_CALL 4
#define RUST_FILE_FAULT_TEST_COW_PREPARE 5
#define RUST_FILE_FAULT_TEST_COW_ALLOC 6
#define RUST_FILE_FAULT_TEST_COW_DO_FAULT 7
#define RUST_FILE_FAULT_TEST_SHARED_CAN_CALL 8
#define RUST_FILE_FAULT_TEST_SHARED_DO_FAULT 9
#define RUST_FILE_FAULT_TEST_SHARED_MKWRITE 10
#define RUST_FILE_FAULT_TEST_FINISH_STABLE 11
#define RUST_FILE_FAULT_TEST_FINISH_PMD 12
#define RUST_FILE_FAULT_TEST_FINISH_ALLOC 13
#define RUST_FILE_FAULT_TEST_FINISH_LOCK 14
#define RUST_FILE_FAULT_TEST_FINISH_CHANGED 15
#define RUST_FILE_FAULT_TEST_FINISH_PUBLISH 16
#define RUST_FILE_FAULT_TEST_STAGE_COUNT 17

#ifdef CONFIG_RUST_FILE_PAGE_FAULT

vm_fault_t finish_fault(struct vm_fault *vmf);
vm_fault_t do_fault(struct vm_fault *vmf);

struct vm_area_struct *rust_helper_file_fault_vma(struct vm_fault *vmf);
unsigned int rust_helper_file_fault_flags(struct vm_fault *vmf);
unsigned long rust_helper_file_fault_address(struct vm_fault *vmf);
pgoff_t rust_helper_file_fault_pgoff(struct vm_fault *vmf);
unsigned long rust_helper_file_fault_vma_flags(struct vm_area_struct *vma);
bool rust_helper_file_fault_vma_has_fault(struct vm_area_struct *vma);
bool rust_helper_file_fault_vma_has_page_mkwrite(struct vm_area_struct *vma);
struct file *rust_helper_file_fault_vma_file(struct vm_area_struct *vma);
struct mm_struct *rust_helper_file_fault_vma_mm(struct vm_area_struct *vma);
struct address_space *rust_helper_file_fault_file_mapping(struct file *file);
pgoff_t rust_helper_file_fault_mapping_file_end(struct address_space *mapping);
bool rust_helper_file_fault_mapping_is_shmem(struct address_space *mapping);

struct page *rust_helper_file_fault_vmf_page(struct vm_fault *vmf);
struct page *rust_helper_file_fault_vmf_cow_page(struct vm_fault *vmf);
void rust_helper_file_fault_set_cow_page(struct vm_fault *vmf,
					 struct folio *folio);
struct folio *rust_helper_file_fault_page_folio(struct page *page);
struct page *rust_helper_file_fault_folio_page(struct folio *folio);
unsigned int rust_helper_file_fault_folio_nr_pages(struct folio *folio);
pgoff_t rust_helper_file_fault_folio_next_index(struct folio *folio);
pgoff_t rust_helper_file_fault_folio_page_idx(struct folio *folio,
					      struct page *page);
bool rust_helper_file_fault_folio_pmd_mappable(struct folio *folio);
vm_fault_t rust_helper_file_fault_stable(struct vm_fault *vmf);
void rust_helper_file_fault_folio_unlock(struct folio *folio);
void rust_helper_file_fault_folio_put(struct folio *folio);
void rust_helper_file_fault_folio_mark_uptodate(struct folio *folio);

bool rust_helper_file_fault_pmd_none(struct vm_fault *vmf);
vm_fault_t rust_helper_file_fault_try_pmd(struct vm_fault *vmf,
					  struct folio *folio,
					  struct page *page);
bool rust_helper_file_fault_install_pte(struct vm_fault *vmf);
bool rust_helper_file_fault_userfaultfd_armed(struct vm_area_struct *vma);
pgoff_t rust_helper_file_fault_vma_start_pgoff(struct vm_area_struct *vma);
unsigned long rust_helper_file_fault_vma_pages(struct vm_area_struct *vma);
unsigned long rust_helper_file_fault_pte_index(unsigned long address);
unsigned long rust_helper_file_fault_ptrs_per_pte(void);
unsigned long rust_helper_file_fault_page_size(void);

bool rust_helper_file_fault_lock_pte(struct vm_fault *vmf,
				     unsigned long address);
bool rust_helper_file_fault_pte_changed(struct vm_fault *vmf);
bool rust_helper_file_fault_pte_range_none(struct vm_fault *vmf,
					   unsigned int nr_pages);
bool rust_helper_file_fault_pte_none(struct vm_fault *vmf);
void rust_helper_file_fault_update_tlb(struct vm_fault *vmf,
				       unsigned long address);
void rust_helper_file_fault_unlock_pte(struct vm_fault *vmf);
void rust_helper_file_fault_map_ref(struct folio *folio, unsigned int nr_pages);
void rust_helper_file_fault_set_pte_range(struct vm_fault *vmf,
					  struct folio *folio,
					  struct page *page,
					  unsigned int nr_pages,
					  unsigned long address);
void rust_helper_file_fault_account_map(struct vm_fault *vmf, bool is_cow,
					unsigned int nr_pages);

vm_fault_t rust_helper_file_fault_can_call(struct vm_fault *vmf);
vm_fault_t rust_helper_file_fault_anon_prepare(struct vm_fault *vmf);
vm_fault_t rust_helper_file_fault_read_page(struct vm_fault *vmf);
vm_fault_t rust_helper_file_fault_around(struct vm_fault *vmf);
bool rust_helper_file_fault_should_around(struct vm_fault *vmf);
struct folio *rust_helper_file_fault_prealloc(struct vm_fault *vmf);
int rust_helper_file_fault_copy_page(struct vm_fault *vmf, struct folio *folio);
vm_fault_t rust_helper_file_fault_page_mkwrite(struct vm_fault *vmf,
					       struct folio *folio);
vm_fault_t rust_helper_file_fault_dirty_shared(struct vm_fault *vmf);
void rust_helper_file_fault_put_page(struct page *page);
void rust_helper_file_fault_unlock_page(struct page *page);
void rust_helper_file_fault_free_prealloc(struct mm_struct *mm,
					  struct vm_fault *vmf);

#ifdef CONFIG_FILE_PAGE_FAULT_KUNIT_TEST
int rust_helper_file_fault_test_failure(unsigned int stage);
void rust_helper_file_fault_test_fail_next(unsigned int stage);
void rust_helper_file_fault_test_reset(void);
void rust_file_page_fault_test_reset(void);
unsigned int rust_file_page_fault_test_count(unsigned int stage);
unsigned int rust_file_page_fault_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_FILE_PAGE_FAULT */

#endif /* _LINUX_FILE_PAGE_FAULT_RUST_H */
