/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_SWAP_PAGE_FAULT_RUST_H
#define _LINUX_SWAP_PAGE_FAULT_RUST_H

#include <linux/mm_types.h>
#include <linux/pgtable.h>
#include <linux/types.h>

struct folio;
struct page;
struct swap_info_struct;
struct vm_area_struct;
struct vm_fault;

#define RUST_SWAP_FAULT_FLAG_WRITE 0x0001U
#define RUST_SWAP_FAULT_FLAG_VMA_LOCK 0x1000U
#define RUST_SWAP_FAULT_VM_WRITE 0x00000002UL
#define RUST_SWAP_FAULT_VM_LOCKED 0x00002000UL
#define RUST_SWAP_FAULT_VM_FAULT_OOM 0x00000001U
#define RUST_SWAP_FAULT_VM_FAULT_SIGBUS 0x00000002U
#define RUST_SWAP_FAULT_VM_FAULT_MAJOR 0x00000004U
#define RUST_SWAP_FAULT_VM_FAULT_HWPOISON 0x00000010U
#define RUST_SWAP_FAULT_VM_FAULT_SIGSEGV 0x00000040U
#define RUST_SWAP_FAULT_VM_FAULT_RETRY 0x00000400U
#define RUST_SWAP_FAULT_VM_FAULT_ERROR 0x00000873U
#define RUST_SWAP_FAULT_RMAP_EXCLUSIVE 0x00000001

struct rust_swap_fault_layout {
	unsigned int nr_pages;
	unsigned long page_idx;
	unsigned long start;
	unsigned long end;
	unsigned long low_bound;
	unsigned long high_bound;
};

#define RUST_SWAP_FAULT_TEST_PTE_UNMAP 0
#define RUST_SWAP_FAULT_TEST_MIGRATION 1
#define RUST_SWAP_FAULT_TEST_DEVICE_EXCLUSIVE 2
#define RUST_SWAP_FAULT_TEST_DEVICE_PRIVATE 3
#define RUST_SWAP_FAULT_TEST_HWPOISON_ENTRY 4
#define RUST_SWAP_FAULT_TEST_MARKER 5
#define RUST_SWAP_FAULT_TEST_BAD_ENTRY 6
#define RUST_SWAP_FAULT_TEST_SWAP_DEVICE 7
#define RUST_SWAP_FAULT_TEST_SWAP_CACHE 8
#define RUST_SWAP_FAULT_TEST_SWAPIN 9
#define RUST_SWAP_FAULT_TEST_SWAPIN_RETRY 10
#define RUST_SWAP_FAULT_TEST_MAJOR 11
#define RUST_SWAP_FAULT_TEST_FOLIO_LOCK 12
#define RUST_SWAP_FAULT_TEST_FOLIO_MATCH 13
#define RUST_SWAP_FAULT_TEST_PAGE_HWPOISON 14
#define RUST_SWAP_FAULT_TEST_KSM_COPY 15
#define RUST_SWAP_FAULT_TEST_THROTTLE 16
#define RUST_SWAP_FAULT_TEST_PTE_RELOCK 17
#define RUST_SWAP_FAULT_TEST_UPTODATE 18
#define RUST_SWAP_FAULT_TEST_LARGE_LAYOUT 19
#define RUST_SWAP_FAULT_TEST_EXCLUSIVE 20
#define RUST_SWAP_FAULT_TEST_RMAP 21
#define RUST_SWAP_FAULT_TEST_INSTALL 22
#define RUST_SWAP_FAULT_TEST_FREE_SWAP 23
#define RUST_SWAP_FAULT_TEST_COW 24
#define RUST_SWAP_FAULT_TEST_STAGE_COUNT 25

#ifdef CONFIG_RUST_SWAP_PAGE_FAULT

vm_fault_t do_swap_page(struct vm_fault *vmf);

struct vm_area_struct *rust_helper_swap_fault_vma(struct vm_fault *vmf);
unsigned int rust_helper_swap_fault_flags(struct vm_fault *vmf);
unsigned long rust_helper_swap_fault_address(struct vm_fault *vmf);
unsigned long rust_helper_swap_fault_vma_flags(struct vm_area_struct *vma);
unsigned long rust_helper_swap_fault_entry(struct vm_fault *vmf);
bool rust_helper_swap_fault_pte_unmap_same(struct vm_fault *vmf);
struct page *rust_helper_swap_fault_vmf_page(struct vm_fault *vmf);

bool rust_helper_swap_fault_is_swap(unsigned long entry);
bool rust_helper_swap_fault_is_migration(unsigned long entry);
bool rust_helper_swap_fault_is_device_exclusive(unsigned long entry);
bool rust_helper_swap_fault_is_device_private(unsigned long entry);
bool rust_helper_swap_fault_is_hwpoison(unsigned long entry);
bool rust_helper_swap_fault_is_marker(unsigned long entry);

void rust_helper_swap_fault_wait_migration(struct vm_fault *vmf);
void rust_helper_swap_fault_set_page(struct vm_fault *vmf, unsigned long entry);
vm_fault_t rust_helper_swap_fault_remove_device_exclusive(struct vm_fault *vmf);
void rust_helper_swap_fault_vma_end_read(struct vm_area_struct *vma);
bool rust_helper_swap_fault_lock_pte(struct vm_fault *vmf,
				     unsigned long address);
bool rust_helper_swap_fault_pte_same(struct vm_fault *vmf);
bool rust_helper_swap_fault_trylock_page(struct page *page);
void rust_helper_swap_fault_get_page(struct page *page);
vm_fault_t rust_helper_swap_fault_migrate_device_private(struct vm_fault *vmf,
							 struct page *page);
void rust_helper_swap_fault_wait_locked_entry(struct vm_fault *vmf,
					      unsigned long entry);
vm_fault_t rust_helper_swap_fault_handle_marker(struct vm_fault *vmf);
void rust_helper_swap_fault_print_bad_pte(struct vm_fault *vmf);

struct swap_info_struct *rust_helper_swap_fault_get_device(unsigned long entry);
void rust_helper_swap_fault_put_device(struct swap_info_struct *si);
struct folio *rust_helper_swap_fault_cache_get(unsigned long entry);
void rust_helper_swap_fault_update_readahead(struct folio *folio,
					     struct vm_area_struct *vma,
					     unsigned long address);
bool rust_helper_swap_fault_is_synchronous(struct swap_info_struct *si);
unsigned long rust_helper_swap_fault_suitable_orders(struct vm_fault *vmf);
struct folio *rust_helper_swap_fault_swapin_sync(unsigned long entry,
						 unsigned long orders,
						 struct vm_fault *vmf);
struct folio *rust_helper_swap_fault_swapin_readahead(unsigned long entry,
						      struct vm_fault *vmf);
bool rust_helper_swap_fault_folio_invalid(struct folio *folio);
void rust_helper_swap_fault_count_major(struct vm_area_struct *vma);
vm_fault_t rust_helper_swap_fault_folio_lock(struct folio *folio,
					     struct vm_fault *vmf);
struct page *rust_helper_swap_fault_folio_file_page(struct folio *folio,
						    unsigned long entry);
bool rust_helper_swap_fault_folio_matches(struct folio *folio,
					  unsigned long entry);
bool rust_helper_swap_fault_page_hwpoison(struct page *page);
struct folio *rust_helper_swap_fault_ksm_copy(struct folio *folio,
					      struct vm_area_struct *vma,
					      unsigned long address);
bool rust_helper_swap_fault_folio_hwpoison_error(struct folio *folio);
void rust_helper_swap_fault_throttle(struct folio *folio);
bool rust_helper_swap_fault_folio_uptodate(struct folio *folio);

bool rust_helper_swap_fault_large_swapcache(struct folio *folio);
void rust_helper_swap_fault_large_layout(struct vm_fault *vmf,
					 struct folio *folio, struct page *page,
					 struct rust_swap_fault_layout *layout);
bool rust_helper_swap_fault_large_pte_match(struct vm_fault *vmf,
					    unsigned long page_idx,
					    unsigned int nr_pages);
void rust_helper_swap_fault_activate_large(struct vm_fault *vmf,
					   unsigned long page_idx);
unsigned long rust_helper_swap_fault_folio_swap(struct folio *folio);
struct page *rust_helper_swap_fault_folio_base_page(struct folio *folio);
bool rust_helper_swap_fault_folio_anon(struct folio *folio);
bool rust_helper_swap_fault_folio_ksm(struct folio *folio);
bool rust_helper_swap_fault_folio_large(struct folio *folio);
bool rust_helper_swap_fault_folio_writeback(struct folio *folio);
bool rust_helper_swap_fault_folio_mlocked(struct folio *folio);
bool rust_helper_swap_fault_folio_swapcache(struct folio *folio);
unsigned int rust_helper_swap_fault_folio_nr_pages(struct folio *folio);
void rust_helper_swap_fault_remove_swapcache(struct folio *folio);
bool rust_helper_swap_fault_warn_dirty(struct folio *folio);
void rust_helper_swap_fault_check_folio(struct folio *folio, struct page *page);
void rust_helper_swap_fault_check_exclusive(struct folio *folio,
					    unsigned long entry,
					    unsigned int nr_pages);
bool rust_helper_swap_fault_pte_exclusive(struct vm_fault *vmf);
bool rust_helper_swap_fault_stable_writes(struct swap_info_struct *si);
void rust_helper_swap_fault_arch_restore(unsigned long entry,
					 struct folio *folio);
void rust_helper_swap_fault_account_swapin(struct vm_area_struct *vma,
					   unsigned int nr_pages);

pte_t rust_helper_swap_fault_make_pte(struct vm_area_struct *vma,
				      struct page *page);
bool rust_helper_swap_fault_pte_swp_soft_dirty(struct vm_fault *vmf);
bool rust_helper_swap_fault_pte_swp_uffd(struct vm_fault *vmf);
pte_t rust_helper_swap_fault_pte_soft_dirty(pte_t pte);
pte_t rust_helper_swap_fault_pte_uffd(pte_t pte);
pte_t rust_helper_swap_fault_pte_modify_none(pte_t pte);
pte_t rust_helper_swap_fault_pte_write(pte_t pte, struct vm_area_struct *vma);
pte_t rust_helper_swap_fault_pte_dirty(pte_t pte);
bool rust_helper_swap_fault_pte_is_write(pte_t pte);
bool rust_helper_swap_fault_vma_writable(struct vm_area_struct *vma);
bool rust_helper_swap_fault_vma_page_wp(struct vm_area_struct *vma, pte_t pte);
bool rust_helper_swap_fault_pte_needs_softdirty_wp(struct vm_area_struct *vma,
						   pte_t pte);
bool rust_helper_swap_fault_vma_rwp(struct vm_area_struct *vma);

void rust_helper_swap_fault_folio_ref_add(struct folio *folio,
					  unsigned int nr_pages);
void rust_helper_swap_fault_flush_icache(struct vm_area_struct *vma,
					 struct page *page,
					 unsigned int nr_pages);
void rust_helper_swap_fault_set_orig_pte(struct vm_fault *vmf, pte_t pte,
					 unsigned long page_idx);
void rust_helper_swap_fault_add_new_anon_rmap(struct folio *folio,
					      struct vm_area_struct *vma,
					      unsigned long address);
void rust_helper_swap_fault_add_lru(struct folio *folio,
				    struct vm_area_struct *vma);
void rust_helper_swap_fault_put_swap(struct folio *folio, struct page *page);
void rust_helper_swap_fault_add_new_anon_rmap_flags(struct folio *folio,
						    struct vm_area_struct *vma,
						    unsigned long address,
						    int rmap_flags);
void rust_helper_swap_fault_check_new_anon(struct folio *folio,
					   unsigned int nr_pages);
/* clang-format off */
void rust_helper_swap_fault_add_anon_rmap_ptes(struct folio *folio,
					       struct page *page,
					       unsigned int nr_pages,
					       struct vm_area_struct *vma,
					       unsigned long address,
					       int rmap_flags);
/* clang-format on */
void rust_helper_swap_fault_check_anon_map(struct folio *folio,
					   struct page *page,
					   unsigned int nr_pages, pte_t pte);
void rust_helper_swap_fault_install_ptes(struct vm_fault *vmf, pte_t pte,
					 unsigned int nr_pages,
					 unsigned long address);

bool rust_helper_swap_fault_swap_full(struct folio *folio);
void rust_helper_swap_fault_free_swap(struct folio *folio);
void rust_helper_swap_fault_folio_unlock(struct folio *folio);
void rust_helper_swap_fault_folio_put(struct folio *folio);
vm_fault_t rust_helper_swap_fault_cow(struct vm_fault *vmf);
void rust_helper_swap_fault_update_mmu(struct vm_fault *vmf, pte_t pte,
				       unsigned int nr_pages,
				       unsigned long address);
void rust_helper_swap_fault_unlock_pte(struct vm_fault *vmf);

#ifdef CONFIG_SWAP_PAGE_FAULT_KUNIT_TEST
int rust_helper_swap_fault_test_failure(unsigned int stage);
void rust_helper_swap_fault_test_fail_next(unsigned int stage);
void rust_helper_swap_fault_test_reset(void);
swp_entry_t rust_helper_swap_fault_test_entry(void);
void rust_helper_swap_fault_test_set_folio(struct folio *folio);
void rust_helper_swap_fault_test_clear_folio(void);
void rust_helper_swap_fault_test_set_cache_miss(bool miss);
int rust_helper_swap_fault_test_prepare_anon(struct vm_area_struct *vma);
void rust_swap_page_fault_test_reset(void);
unsigned int rust_swap_page_fault_test_count(unsigned int stage);
unsigned int rust_swap_page_fault_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_SWAP_PAGE_FAULT */

#endif /* _LINUX_SWAP_PAGE_FAULT_RUST_H */
