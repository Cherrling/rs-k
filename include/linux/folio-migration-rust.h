/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_FOLIO_MIGRATION_RUST_H
#define _LINUX_FOLIO_MIGRATION_RUST_H

#include <linux/migrate.h>
#include <linux/mm_types.h>
#include <linux/types.h>

struct anon_vma;
struct folio;

#define RUST_FOLIO_MIGRATION_WAS_MAPPED 0x1U
#define RUST_FOLIO_MIGRATION_WAS_MLOCKED 0x2U
#define RUST_FOLIO_MIGRATION_OLD_STATES \
	(RUST_FOLIO_MIGRATION_WAS_MAPPED | RUST_FOLIO_MIGRATION_WAS_MLOCKED)

#define RUST_FOLIO_MIG_HUGE_SUPPORT 0
#define RUST_FOLIO_MIG_HUGE_LAST_REF 1
#define RUST_FOLIO_MIG_HUGE_ALLOC 2
#define RUST_FOLIO_MIG_HUGE_SRC_LOCK 3
#define RUST_FOLIO_MIG_HUGE_DST_LOCK 4
#define RUST_FOLIO_MIG_HUGE_MOVE 5
#define RUST_FOLIO_MIG_BATCH_SPLIT 6
#define RUST_FOLIO_MIG_BATCH_LAST_REF 7
#define RUST_FOLIO_MIG_UNMAP_ALLOC 8
#define RUST_FOLIO_MIG_UNMAP_SRC_LOCK 9
#define RUST_FOLIO_MIG_UNMAP_WRITEBACK 10
#define RUST_FOLIO_MIG_UNMAP_ANON_VMA 11
#define RUST_FOLIO_MIG_UNMAP_DST_LOCK 12
#define RUST_FOLIO_MIG_UNMAP_MOVABLE 13
#define RUST_FOLIO_MIG_UNMAP_PRIVATE 14
#define RUST_FOLIO_MIG_UNMAP_MAPPED 15
#define RUST_FOLIO_MIG_MOVE_EXTRACT 16
#define RUST_FOLIO_MIG_MOVE_MOVABLE 17
#define RUST_FOLIO_MIG_MOVE_MAPPING 18
#define RUST_FOLIO_MIG_MOVE_DEFERRED 19
#define RUST_FOLIO_MIG_MOVE_LRU 20
#define RUST_FOLIO_MIG_MOVE_PTES 21
#define RUST_FOLIO_MIG_MOVE_FINISH 22
#define RUST_FOLIO_MIG_UNDO_SRC 23
#define RUST_FOLIO_MIG_UNDO_DST 24
#define RUST_FOLIO_MIG_OUTER 25
#define RUST_FOLIO_MIG_HUGE_DONE 26
#define RUST_FOLIO_MIG_STAGE_COUNT 27

#ifdef CONFIG_RUST_FOLIO_MIGRATION

unsigned int rust_helper_folio_mig_max_batched(void);

bool rust_helper_folio_mig_current_memalloc(void);
void rust_helper_folio_mig_cond_resched(void);
void rust_helper_folio_mig_cond_resched_tasks_rcu_qs(void);
bool rust_helper_folio_mig_thp_supported(void);
bool rust_helper_folio_mig_huge_supported(struct folio *folio);
void rust_helper_folio_mig_warn_batch_mode(unsigned int mode, bool empty,
					   bool singular);

struct folio *rust_helper_folio_mig_first_folio(struct list_head *head);
struct folio *rust_helper_folio_mig_next_folio(struct list_head *head,
					       struct folio *folio);
struct list_head *rust_helper_folio_mig_prev_lru(struct folio *folio);
bool rust_helper_folio_mig_list_empty(struct list_head *head);
bool rust_helper_folio_mig_list_singular(struct list_head *head);
void rust_helper_folio_mig_list_init(struct list_head *head);
void rust_helper_folio_mig_list_add(struct folio *folio,
				    struct list_head *head);
void rust_helper_folio_mig_list_add_tail(struct folio *folio,
					 struct list_head *head);
void rust_helper_folio_mig_list_move(struct folio *folio,
				     struct list_head *head);
void rust_helper_folio_mig_list_move_tail(struct folio *folio,
					  struct list_head *head);
void rust_helper_folio_mig_list_del(struct folio *folio);
void rust_helper_folio_mig_list_splice(struct list_head *list,
				       struct list_head *head);
void rust_helper_folio_mig_list_splice_tail(struct list_head *list,
					    struct list_head *head);
void rust_helper_folio_mig_list_splice_init(struct list_head *list,
					    struct list_head *head);
void rust_helper_folio_mig_list_splice_tail_init(struct list_head *list,
						 struct list_head *head);
void rust_helper_folio_mig_list_cut_before(struct list_head *list,
					   struct list_head *head,
					   struct list_head *entry);
void rust_helper_folio_mig_list_cut_through(struct list_head *list,
					    struct list_head *head,
					    struct folio *last);

bool rust_helper_folio_mig_test_hugetlb(struct folio *folio);
bool rust_helper_folio_mig_test_large(struct folio *folio);
bool rust_helper_folio_mig_test_pmd_mappable(struct folio *folio);
bool rust_helper_folio_mig_test_mlocked(struct folio *folio);
bool rust_helper_folio_mig_test_writeback(struct folio *folio);
bool rust_helper_folio_mig_test_uptodate(struct folio *folio);
bool rust_helper_folio_mig_test_anon(struct folio *folio);
bool rust_helper_folio_mig_test_ksm(struct folio *folio);
bool rust_helper_folio_mig_test_private(struct folio *folio);
bool rust_helper_folio_mig_test_mapped(struct folio *folio);
bool rust_helper_folio_mig_test_partially_mapped(struct folio *folio);
bool rust_helper_folio_mig_test_movable(struct folio *folio);
bool rust_helper_folio_mig_has_mapping(struct folio *folio);
int rust_helper_folio_mig_ref_count(struct folio *folio);
unsigned int rust_helper_folio_mig_nr_pages(struct folio *folio);
unsigned int rust_helper_folio_mig_order(struct folio *folio);

bool rust_helper_folio_mig_trylock(struct folio *folio);
void rust_helper_folio_mig_lock(struct folio *folio);
void rust_helper_folio_mig_unlock(struct folio *folio);
void rust_helper_folio_mig_wait_writeback(struct folio *folio);
void rust_helper_folio_mig_clear_active(struct folio *folio);
void rust_helper_folio_mig_clear_unevictable(struct folio *folio);

struct anon_vma *rust_helper_folio_mig_get_anon_vma(struct folio *folio);
void rust_helper_folio_mig_put_anon_vma(struct anon_vma *anon_vma);
void rust_helper_folio_mig_set_migrate_info(struct folio *folio,
					    unsigned long info);
unsigned long rust_helper_folio_mig_migrate_info(struct folio *folio);
void rust_helper_folio_mig_check_anon_mapping(struct folio *folio,
					      struct anon_vma *anon_vma);

void rust_helper_folio_mig_try_to_migrate(struct folio *folio, bool async_mode);
bool rust_helper_folio_mig_try_to_free_buffers(struct folio *folio);
void rust_helper_folio_mig_add_lru(struct folio *folio);
void rust_helper_folio_mig_lru_add_drain(void);
void rust_helper_folio_mig_deferred_split(struct folio *dst, struct folio *src,
					  bool partially_mapped);
void rust_helper_folio_mig_remove_migration_ptes(struct folio *src,
						 struct folio *dst);
void rust_helper_folio_mig_set_owner_reason(struct folio *dst,
					    unsigned int reason);
void rust_helper_folio_mig_put_folio(struct folio *folio);
void rust_helper_folio_mig_done(struct folio *folio, unsigned int reason);
void rust_helper_folio_mig_putback_hugetlb(struct folio *folio);
bool rust_helper_folio_mig_hugetlb_has_subpool(struct folio *folio);
bool rust_helper_folio_mig_hugetlb_has_mapping(struct folio *folio);
struct address_space *
rust_helper_folio_mig_hugetlb_lock_mapping(struct folio *folio);
void rust_helper_folio_mig_hugetlb_unlock_mapping(struct address_space *mapping);
void rust_helper_folio_mig_hugetlb_try_to_migrate(struct folio *folio,
						  bool rmap_locked);
void rust_helper_folio_mig_hugetlb_remove_ptes(struct folio *src,
					       struct folio *dst,
					       bool rmap_locked);
void rust_helper_folio_mig_hugetlb_move_state(struct folio *src,
					      struct folio *dst,
					      unsigned int reason);

int rust_helper_folio_mig_move_to_new(struct folio *dst, struct folio *src,
				      unsigned int mode);
int rust_helper_folio_mig_move_movable_ops(struct folio *dst, struct folio *src,
					   unsigned int mode);
int rust_helper_folio_mig_try_split(struct folio *folio,
				    struct list_head *split_folios,
				    unsigned int mode);
void rust_helper_folio_mig_flush_unmap(void);

void rust_helper_folio_mig_undo_src(struct folio *src, bool was_mapped,
				    struct anon_vma *anon_vma, bool locked,
				    struct list_head *ret_folios);
void rust_helper_folio_mig_undo_dst(struct folio *dst, bool locked,
				    free_folio_t put_new_folio,
				    unsigned long private);

void rust_helper_folio_mig_count_vm_events(unsigned long success,
					   unsigned long failed_pages,
					   unsigned long thp_success,
					   unsigned long thp_failed,
					   unsigned long thp_split);
void rust_helper_folio_mig_trace_start(unsigned int mode, unsigned int reason);
void rust_helper_folio_mig_trace(unsigned long success,
				 unsigned long failed_pages,
				 unsigned long thp_success,
				 unsigned long thp_failed,
				 unsigned long thp_split, unsigned long split,
				 unsigned int mode, unsigned int reason);

#ifdef CONFIG_FOLIO_MIGRATION_KUNIT_TEST
int rust_helper_folio_mig_test_failure(unsigned int stage);
void rust_helper_folio_mig_fail_next(unsigned int stage);
void rust_helper_folio_mig_test_reset(void);
int rust_folio_mig_stage_count(unsigned int stage);
int rust_folio_mig_failure_count(void);
void rust_folio_mig_reset(void);
#endif

#endif /* CONFIG_RUST_FOLIO_MIGRATION */

#endif /* _LINUX_FOLIO_MIGRATION_RUST_H */
