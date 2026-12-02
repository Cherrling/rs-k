/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_WRITE_PROTECT_FAULT_RUST_H
#define _LINUX_WRITE_PROTECT_FAULT_RUST_H

#include <linux/mm_types.h>
#include <linux/pgtable.h>
#include <linux/types.h>

struct folio;
struct mm_struct;
struct page;
struct vm_area_struct;
struct vm_fault;

#define RUST_WP_FAULT_FLAG_WRITE		0x0001U
#define RUST_WP_FAULT_FLAG_UNSHARE		0x0400U
#define RUST_WP_FAULT_FLAG_VMA_LOCK		0x1000U
#define RUST_WP_FAULT_VM_FAULT_OOM		0x00000001U
#define RUST_WP_FAULT_VM_FAULT_SIGBUS		0x00000002U
#define RUST_WP_FAULT_VM_FAULT_HWPOISON		0x00000010U
#define RUST_WP_FAULT_VM_FAULT_SIGSEGV		0x00000040U
#define RUST_WP_FAULT_VM_FAULT_NOPAGE		0x00000100U
#define RUST_WP_FAULT_VM_FAULT_RETRY		0x00000400U
#define RUST_WP_FAULT_VM_FAULT_FALLBACK		0x00000800U
#define RUST_WP_FAULT_VM_FAULT_COMPLETED	0x00004000U
#define RUST_WP_FAULT_VM_FAULT_ERROR		0x00000873U
#define RUST_WP_FAULT_EHWPOISON			133

#define RUST_WP_FAULT_TEST_USERFAULTFD		0
#define RUST_WP_FAULT_TEST_USERFAULTFD_CLEAR	1
#define RUST_WP_FAULT_TEST_TLB_FLUSH		2
#define RUST_WP_FAULT_TEST_NORMAL_PAGE		3
#define RUST_WP_FAULT_TEST_SHARED_PFN		4
#define RUST_WP_FAULT_TEST_PFN_MKWRITE		5
#define RUST_WP_FAULT_TEST_PFN_FINISH		6
#define RUST_WP_FAULT_TEST_SHARED_PAGE		7
#define RUST_WP_FAULT_TEST_PAGE_MKWRITE		8
#define RUST_WP_FAULT_TEST_SHARED_DIRTY		9
#define RUST_WP_FAULT_TEST_REUSE_CHECK		10
#define RUST_WP_FAULT_TEST_REUSE		11
#define RUST_WP_FAULT_TEST_UNSHARE		12
#define RUST_WP_FAULT_TEST_COW_REFERENCE	13
#define RUST_WP_FAULT_TEST_COW_UNMAP		14
#define RUST_WP_FAULT_TEST_COW_PREPARE		15
#define RUST_WP_FAULT_TEST_COW_ALLOC		16
#define RUST_WP_FAULT_TEST_COW_COPY		17
#define RUST_WP_FAULT_TEST_COW_NOTIFIER		18
#define RUST_WP_FAULT_TEST_COW_RELOCK		19
#define RUST_WP_FAULT_TEST_COW_ACCOUNT		20
#define RUST_WP_FAULT_TEST_COW_RMAP		21
#define RUST_WP_FAULT_TEST_COW_INSTALL		22
#define RUST_WP_FAULT_TEST_COW_RELEASE		23
#define RUST_WP_FAULT_TEST_STAGE_COUNT		24

#ifdef CONFIG_RUST_WRITE_PROTECT_FAULT

vm_fault_t do_wp_page(struct vm_fault *vmf);

struct vm_area_struct *rust_helper_wp_fault_vma(struct vm_fault *vmf);
unsigned int rust_helper_wp_fault_flags(struct vm_fault *vmf);
unsigned long rust_helper_wp_fault_address(struct vm_fault *vmf);
pte_t rust_helper_wp_fault_orig_pte(struct vm_fault *vmf);
pte_t rust_helper_wp_fault_current_pte(struct vm_fault *vmf);
struct page *rust_helper_wp_fault_page(struct vm_fault *vmf);
void rust_helper_wp_fault_set_page(struct vm_fault *vmf, struct page *page);
void rust_helper_wp_fault_unlock_pte(struct vm_fault *vmf);

bool rust_helper_wp_fault_userfaultfd_pte_wp(struct vm_area_struct *vma,
					    pte_t pte);
bool rust_helper_wp_fault_userfaultfd_wp_async(struct vm_area_struct *vma);
bool rust_helper_wp_fault_userfaultfd_wp(struct vm_area_struct *vma);
bool rust_helper_wp_fault_tlb_flush_pending(struct vm_area_struct *vma);
void rust_helper_wp_fault_flush_tlb_page(struct vm_area_struct *vma,
					 unsigned long address);
pte_t rust_helper_wp_fault_clear_uffd(struct vm_fault *vmf);
unsigned long rust_helper_wp_fault_uffd_wp_reason(void);
vm_fault_t rust_helper_wp_fault_handle_userfault(struct vm_fault *vmf,
						 unsigned long reason);

struct page *rust_helper_wp_fault_normal_page(struct vm_fault *vmf,
					      pte_t entry);
bool rust_helper_wp_fault_vma_shared(struct vm_area_struct *vma);
bool rust_helper_wp_fault_is_fsdax_page(struct page *page);
bool rust_helper_wp_fault_has_pfn_mkwrite(struct vm_area_struct *vma);
bool rust_helper_wp_fault_has_page_mkwrite(struct vm_area_struct *vma);
vm_fault_t rust_helper_wp_fault_can_call_fault(struct vm_fault *vmf);
vm_fault_t rust_helper_wp_fault_pfn_mkwrite(struct vm_fault *vmf);
vm_fault_t rust_helper_wp_fault_do_page_mkwrite(struct vm_fault *vmf,
						struct folio *folio);
vm_fault_t rust_helper_wp_fault_finish_mkwrite(struct vm_fault *vmf,
					       struct folio *folio);

struct folio *rust_helper_wp_fault_page_folio(struct page *page);
void rust_helper_wp_fault_folio_get(struct folio *folio);
void rust_helper_wp_fault_folio_put(struct folio *folio);
void rust_helper_wp_fault_folio_lock(struct folio *folio);
void rust_helper_wp_fault_folio_unlock(struct folio *folio);
bool rust_helper_wp_fault_folio_anon(struct folio *folio);
bool rust_helper_wp_fault_page_exclusive(struct page *page);
void rust_helper_wp_fault_set_page_exclusive(struct page *page);
bool rust_helper_wp_fault_can_reuse_anon_folio(struct folio *folio,
					       struct vm_area_struct *vma);
void rust_helper_wp_fault_reuse(struct vm_fault *vmf, struct folio *folio);
void rust_helper_wp_fault_count_ksm_cow(struct folio *folio);
vm_fault_t rust_helper_wp_fault_dirty_shared_page(struct vm_fault *vmf);

void rust_helper_wp_fault_delayacct_start(void);
void rust_helper_wp_fault_delayacct_end(void);
vm_fault_t rust_helper_wp_fault_anon_prepare(struct vm_fault *vmf);
bool rust_helper_wp_fault_pfn_is_zero(struct vm_fault *vmf);
struct folio *rust_helper_wp_fault_prealloc(struct vm_fault *vmf,
					    bool pfn_is_zero);
int rust_helper_wp_fault_copy_user(struct folio *new_folio,
				   struct page *old_page,
				   struct vm_fault *vmf);
void rust_helper_wp_fault_copy_meta(struct folio *new_folio,
				    struct page *old_page);
void rust_helper_wp_fault_mark_uptodate(struct folio *new_folio);
void rust_helper_wp_fault_range_init(struct vm_fault *vmf, void *range);
void rust_helper_wp_fault_range_start(void *range);
void rust_helper_wp_fault_range_end(void *range);
bool rust_helper_wp_fault_lock_pte(struct vm_fault *vmf);
bool rust_helper_wp_fault_pte_same(struct vm_fault *vmf);
void rust_helper_wp_fault_update_tlb(struct vm_fault *vmf);
void rust_helper_wp_fault_account_file_to_anon(struct vm_fault *vmf,
					       struct folio *old_folio);
void rust_helper_wp_fault_account_zero_page(struct vm_fault *vmf);
void rust_helper_wp_fault_rollback_account(struct vm_fault *vmf,
					   struct folio *old_folio);
void rust_helper_wp_fault_flush_cache(struct vm_fault *vmf);
pte_t rust_helper_wp_fault_make_copy_pte(struct vm_fault *vmf,
					 struct folio *new_folio,
					 bool unshare);
void rust_helper_wp_fault_clear_flush(struct vm_fault *vmf);
void rust_helper_wp_fault_add_new_anon_rmap(struct vm_fault *vmf,
					    struct folio *new_folio);
void rust_helper_wp_fault_add_lru(struct vm_fault *vmf,
				  struct folio *new_folio);
bool rust_helper_wp_fault_check_unshare_pte(bool unshare, pte_t entry);
void rust_helper_wp_fault_set_pte(struct vm_fault *vmf, pte_t entry);
void rust_helper_wp_fault_update_mmu(struct vm_fault *vmf);
void rust_helper_wp_fault_remove_rmap(struct vm_fault *vmf,
				      struct folio *old_folio);
void rust_helper_wp_fault_free_swap_cache(struct folio *folio);

#ifdef CONFIG_WRITE_PROTECT_FAULT_KUNIT_TEST
int rust_helper_wp_fault_test_failure(unsigned int stage);
void rust_helper_wp_fault_test_fail_next(unsigned int stage);
void rust_helper_wp_fault_test_reset(void);
#ifdef CONFIG_USERFAULTFD
int rust_helper_wp_fault_test_userfaultfd_setup(unsigned long start,
						unsigned long end,
						bool async);
#endif
int rust_wp_fault_test_count(unsigned int stage);
int rust_wp_fault_test_failure_count(void);
void rust_write_protect_fault_test_reset(void);
#endif

#endif /* CONFIG_RUST_WRITE_PROTECT_FAULT */

#endif /* _LINUX_WRITE_PROTECT_FAULT_RUST_H */
