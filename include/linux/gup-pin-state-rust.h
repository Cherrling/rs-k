/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_GUP_PIN_STATE_RUST_H
#define _LINUX_GUP_PIN_STATE_RUST_H

#include <linux/mm.h>
#include <linux/types.h>

#ifdef CONFIG_RUST_GUP_PIN_STATE

/*
 * Keep the FOLL bit values visible to bindgen without exporting the full
 * mm/internal.h interface to Rust. mm/gup.c verifies every value.
 */
enum {
	RUST_GUP_PIN_FOLL_WRITE = BIT(0),
	RUST_GUP_PIN_FOLL_GET = BIT(1),
	RUST_GUP_PIN_FOLL_DUMP = BIT(2),
	RUST_GUP_PIN_FOLL_FORCE = BIT(3),
	RUST_GUP_PIN_FOLL_NOWAIT = BIT(4),
	RUST_GUP_PIN_FOLL_NOFAULT = BIT(5),
	RUST_GUP_PIN_FOLL_HWPOISON = BIT(6),
	RUST_GUP_PIN_FOLL_ANON = BIT(7),
	RUST_GUP_PIN_FOLL_LONGTERM = BIT(8),
	RUST_GUP_PIN_FOLL_SPLIT_PMD = BIT(9),
	RUST_GUP_PIN_FOLL_PCI_P2PDMA = BIT(10),
	RUST_GUP_PIN_FOLL_INTERRUPTIBLE = BIT(11),
	RUST_GUP_PIN_FOLL_HONOR_NUMA_FAULT = BIT(12),
	RUST_GUP_PIN_FOLL_TOUCH = BIT(16),
	RUST_GUP_PIN_FOLL_TRIED = BIT(17),
	RUST_GUP_PIN_FOLL_REMOTE = BIT(18),
	RUST_GUP_PIN_FOLL_PIN = BIT(19),
	RUST_GUP_PIN_FOLL_FAST_ONLY = BIT(20),
	RUST_GUP_PIN_FOLL_UNLOCKABLE = BIT(21),
	RUST_GUP_PIN_FOLL_MADV_POPULATE = BIT(22),
};

unsigned long rust_helper_gup_pin_untagged_addr(unsigned long addr);
unsigned long rust_helper_gup_pin_untagged_addr_remote(struct mm_struct *mm,
						       unsigned long addr);
struct mm_struct *rust_helper_gup_pin_current_mm(void);
bool rust_helper_gup_pin_fatal_signal_pending(void);
bool rust_helper_gup_pin_signal_pending(void);
void rust_helper_gup_pin_cond_resched(void);
bool rust_helper_gup_pin_warn_on_once(bool condition);
bool rust_helper_gup_pin_vm_warn_on_once(bool condition);
void rust_helper_gup_pin_bug_on(bool condition);
bool rust_helper_gup_pin_is_err_value(unsigned long value);

struct vm_area_struct *rust_helper_gup_pin_vma_lookup(struct mm_struct *mm,
						      unsigned long addr);
struct vm_area_struct *rust_helper_gup_pin_madv_vma_lookup(struct mm_struct *mm,
							   unsigned long addr);
unsigned long rust_helper_gup_pin_vma_end(struct vm_area_struct *vma);
vm_flags_t rust_helper_gup_pin_vma_flags(struct vm_area_struct *vma);
bool rust_helper_gup_pin_vma_is_anonymous(struct vm_area_struct *vma);
bool rust_helper_gup_pin_vma_is_fsdax(struct vm_area_struct *vma);
bool rust_helper_gup_pin_vma_is_hugetlb(struct vm_area_struct *vma);
bool rust_helper_gup_pin_vma_is_secretmem(struct vm_area_struct *vma);
bool rust_helper_gup_pin_vma_needs_dirty_tracking(struct vm_area_struct *vma);
bool rust_helper_gup_pin_vma_is_cow(struct vm_area_struct *vma);
bool rust_helper_gup_pin_vma_is_shadow_stack(struct vm_area_struct *vma);
bool rust_helper_gup_pin_arch_vma_access_permitted(struct vm_area_struct *vma,
						   bool write, bool execute,
						   bool foreign);
bool rust_helper_gup_pin_in_gate_area(struct mm_struct *mm, unsigned long addr);
int rust_helper_gup_pin_get_gate_page(struct mm_struct *mm,
				      unsigned long address,
				      unsigned int gup_flags,
				      struct vm_area_struct **vma,
				      struct page **page);

int rust_helper_gup_pin_mmap_read_lock_killable(struct mm_struct *mm);
void rust_helper_gup_pin_mmap_read_unlock(struct mm_struct *mm);
void rust_helper_gup_pin_mmap_assert_locked(const struct mm_struct *mm);
void rust_helper_gup_pin_mm_set_has_pinned(struct mm_struct *mm);
unsigned int rust_helper_gup_pin_memalloc_pin_save(void);
void rust_helper_gup_pin_memalloc_pin_restore(unsigned int flags);
void rust_helper_gup_pin_might_lock_mmap(struct mm_struct *mm);
unsigned long rust_helper_gup_pin_task_size_max(void);

struct page *rust_helper_gup_pin_follow_page(struct vm_area_struct *vma,
					     unsigned long addr,
					     unsigned int flags,
					     unsigned long *page_mask);
vm_fault_t rust_helper_gup_pin_handle_mm_fault(struct vm_area_struct *vma,
					       unsigned long address,
					       unsigned int flags);
int rust_helper_gup_pin_vm_fault_to_errno(unsigned int fault,
					  unsigned int flags);
int rust_helper_gup_pin_page_error_code(const struct page *page);
int rust_helper_gup_pin_try_grab_folio(struct folio *folio, int refs,
				       unsigned int flags);
void rust_helper_gup_pin_put_folio(struct folio *folio, int refs,
				   unsigned int flags);
struct folio *rust_helper_gup_pin_page_folio(struct page *page);
void rust_helper_gup_pin_flush_page(struct vm_area_struct *vma,
				    struct page *page, unsigned long addr);
long rust_helper_gup_pin_migrate_longterm(unsigned long nr_pages,
					  struct page **pages);

bool rust_helper_gup_pin_gup_fast_seq_begin(struct mm_struct *mm,
					    unsigned int *seq);
bool rust_helper_gup_pin_gup_fast_seq_retry(struct mm_struct *mm,
					    unsigned int seq);
unsigned long rust_helper_gup_pin_local_irq_save(void);
void rust_helper_gup_pin_local_irq_restore(unsigned long flags);
bool rust_helper_gup_pin_fast_permitted(unsigned long start, unsigned long end);
void rust_helper_gup_pin_fast_walk(unsigned long start, unsigned long end,
				   unsigned int flags, struct page **pages,
				   int *nr);

void rust_helper_gup_pin_sanity_check_pages(struct page **pages,
					    unsigned long npages);
bool rust_helper_gup_pin_folio_is_dirty(const struct folio *folio);
void rust_helper_gup_pin_folio_lock_mark_dirty_unlock(struct folio *folio);
struct folio *rust_helper_gup_pin_range_folio(struct page *page,
					      unsigned long npages,
					      unsigned long i,
					      unsigned int *ntails);
bool rust_helper_gup_pin_page_range_contiguous(struct page *page,
					       unsigned long npages);

#ifdef CONFIG_GUP_PIN_STATE_KUNIT_TEST

#define RUST_GUP_PIN_STATE_ENTRY_UNPIN_PAGE 1
#define RUST_GUP_PIN_STATE_ENTRY_UNPIN_DIRTY 2
#define RUST_GUP_PIN_STATE_ENTRY_UNPIN_RANGE_DIRTY 3
#define RUST_GUP_PIN_STATE_ENTRY_UNPIN_PAGES 4
#define RUST_GUP_PIN_STATE_ENTRY_UNPIN_FOLIO 5
#define RUST_GUP_PIN_STATE_ENTRY_GET_REMOTE 6
#define RUST_GUP_PIN_STATE_ENTRY_GET 7
#define RUST_GUP_PIN_STATE_ENTRY_GET_UNLOCKED 8
#define RUST_GUP_PIN_STATE_ENTRY_GET_FAST_ONLY 9
#define RUST_GUP_PIN_STATE_ENTRY_GET_FAST 10
#define RUST_GUP_PIN_STATE_ENTRY_PIN_FAST 11
#define RUST_GUP_PIN_STATE_ENTRY_PIN_REMOTE 12
#define RUST_GUP_PIN_STATE_ENTRY_PIN 13
#define RUST_GUP_PIN_STATE_ENTRY_PIN_UNLOCKED 14

#define RUST_GUP_PIN_STATE_STAGE_ENTRY 0
#define RUST_GUP_PIN_STATE_STAGE_ACQUIRED 1
#define RUST_GUP_PIN_STATE_STAGE_ROLLBACK 2
#define RUST_GUP_PIN_STATE_STAGE_COMPLETE 3

void rust_gup_pin_state_test_reset(void);
void rust_gup_pin_state_test_fail_next(u32 entry);
void rust_gup_pin_state_test_fail_after(u32 entry, u32 after);
u32 rust_gup_pin_state_test_failures(void);
u32 rust_gup_pin_state_test_count(u32 entry, u32 stage);

#endif /* CONFIG_GUP_PIN_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_GUP_PIN_STATE */

#endif /* _LINUX_GUP_PIN_STATE_RUST_H */
