/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers and ABI for native swap slot state.
 */

#ifndef _LINUX_SWAP_SLOT_STATE_RUST_H
#define _LINUX_SWAP_SLOT_STATE_RUST_H

#include <linux/errno.h>
#include <linux/list.h>
#include <linux/swap.h>
#include <linux/types.h>

struct folio;
struct swap_cluster_info;

#define RUST_SWAP_SLOT_ENTRY_INVALID		0

#define RUST_SWAP_SLOT_CLUSTER_FLAG_NONE	0
#define RUST_SWAP_SLOT_CLUSTER_FLAG_FREE	1
#define RUST_SWAP_SLOT_CLUSTER_FLAG_NONFULL	2
#define RUST_SWAP_SLOT_CLUSTER_FLAG_FRAG	3
#define RUST_SWAP_SLOT_CLUSTER_FLAG_FULL	4
#define RUST_SWAP_SLOT_CLUSTER_FLAG_DISCARD	5

#define RUST_SWAP_SLOT_MOVE_FREE		0
#define RUST_SWAP_SLOT_MOVE_NONFULL		1
#define RUST_SWAP_SLOT_MOVE_FRAG		2
#define RUST_SWAP_SLOT_MOVE_FULL		3

#define RUST_SWAP_SLOT_STAGE_ALLOC		0
#define RUST_SWAP_SLOT_STAGE_SCAN		1
#define RUST_SWAP_SLOT_STAGE_RELOCATE		2
#define RUST_SWAP_SLOT_STAGE_PUT		3
#define RUST_SWAP_SLOT_STAGE_RELEASE		4
#define RUST_SWAP_SLOT_STAGE_RECLAIM		5
#define RUST_SWAP_SLOT_STAGE_RANGE_ALLOC	6
#define RUST_SWAP_SLOT_STAGE_RANGE_FREE		7
#define RUST_SWAP_SLOT_STAGE_COUNT		8

#ifdef CONFIG_RUST_SWAP_SLOT_STATE

bool swap_usage_add(struct swap_info_struct *si, unsigned int nr_entries);
void swap_usage_sub(struct swap_info_struct *si, unsigned int nr_entries);
void swap_range_alloc(struct swap_info_struct *si, unsigned int nr_entries);
void swap_range_free(struct swap_info_struct *si, unsigned long offset,
		     unsigned int nr_entries);
void relocate_cluster(struct swap_info_struct *si,
		      struct swap_cluster_info *ci);
bool __swap_cluster_alloc_entries(struct swap_info_struct *si,
				  struct swap_cluster_info *ci,
				  struct folio *folio,
				  unsigned int ci_off);
unsigned int alloc_swap_scan_cluster(struct swap_info_struct *si,
				     struct swap_cluster_info *ci,
				     struct folio *folio,
				     unsigned long offset);
void __swap_cluster_put_entry(struct swap_cluster_info *ci,
			      unsigned int ci_off);
void __swap_cluster_free_entries(struct swap_info_struct *si,
				 struct swap_cluster_info *ci,
				 unsigned int ci_start,
				 unsigned int nr_pages);
void swap_put_entries_cluster(struct swap_info_struct *si,
			      unsigned long offset, int nr,
			      bool reclaim_cache);

unsigned int rust_helper_swap_slot_cluster_size(void);
int rust_helper_swap_slot_count_max(void);
unsigned long rust_helper_swap_slot_offlist_bit(void);

bool rust_helper_swap_slot_writeok(const struct swap_info_struct *si);
bool rust_helper_swap_slot_discardable(const struct swap_info_struct *si);
unsigned int rust_helper_swap_slot_pages(const struct swap_info_struct *si);
int rust_helper_swap_slot_type(const struct swap_info_struct *si);
void rust_helper_swap_slot_set_next(struct swap_info_struct *si,
				    unsigned int order, unsigned int next);
struct swap_cluster_info *
rust_helper_swap_slot_cluster_lock(struct swap_info_struct *si,
				   unsigned long offset);
void rust_helper_swap_slot_lock_cluster(struct swap_cluster_info *ci);
void rust_helper_swap_slot_cluster_unlock(struct swap_cluster_info *ci);

unsigned int rust_helper_swap_slot_cluster_offset(struct swap_info_struct *si,
						  struct swap_cluster_info *ci);
u16 rust_helper_swap_slot_cluster_count(const struct swap_cluster_info *ci);
void rust_helper_swap_slot_set_cluster_count(struct swap_cluster_info *ci,
					     u16 count);
u8 rust_helper_swap_slot_cluster_flags(const struct swap_cluster_info *ci);
u8 rust_helper_swap_slot_cluster_order(const struct swap_cluster_info *ci);
void rust_helper_swap_slot_set_cluster_order(struct swap_cluster_info *ci,
					     u8 order);
bool rust_helper_swap_slot_cluster_empty(const struct swap_cluster_info *ci);
bool rust_helper_swap_slot_cluster_usable(struct swap_cluster_info *ci,
					  unsigned int order);
bool rust_helper_swap_slot_cluster_discard(const struct swap_cluster_info *ci);
void rust_helper_swap_slot_assert_empty(struct swap_cluster_info *ci,
					unsigned int ci_off,
					unsigned int nr_pages);
unsigned int rust_helper_swap_slot_folio_order(const struct folio *folio);
void rust_helper_swap_slot_cache_add_folio(struct swap_cluster_info *ci,
					   struct folio *folio,
					   int type, unsigned long offset);
void rust_helper_swap_slot_cache_add_hibernation(struct swap_cluster_info *ci,
						 unsigned int ci_off);
void rust_helper_swap_slot_invalid_alloc(void);

unsigned long rust_helper_swap_slot_table_get(struct swap_cluster_info *ci,
					      unsigned int ci_off);
unsigned long rust_helper_swap_slot_table_get_rcu(struct swap_cluster_info *ci,
						  unsigned int ci_off);
void rust_helper_swap_slot_table_set_count(struct swap_cluster_info *ci,
					   unsigned int ci_off, int count);
void rust_helper_swap_slot_table_clear(struct swap_cluster_info *ci,
				       unsigned int ci_off);
int rust_helper_swap_slot_tb_count(unsigned long value);
bool rust_helper_swap_slot_tb_null(unsigned long value);
bool rust_helper_swap_slot_tb_folio(unsigned long value);
void rust_helper_swap_slot_warn_count(unsigned long value);
void rust_helper_swap_slot_warn_extend_count(unsigned int count);
void rust_helper_swap_slot_warn_release(unsigned long value);
void rust_helper_swap_slot_warn_release_count(unsigned int ci_count,
					      unsigned int nr_pages);
void rust_helper_swap_slot_clear_zero(struct swap_cluster_info *ci,
				      unsigned int ci_off);
unsigned short rust_helper_swap_slot_clear_memcg(struct swap_cluster_info *ci,
						 unsigned int ci_off);
void rust_helper_swap_slot_uncharge_memcg(unsigned short id,
					  unsigned int nr_pages);

unsigned int rust_helper_swap_slot_extend(const struct swap_cluster_info *ci,
					  unsigned int ci_off);
void rust_helper_swap_slot_set_extend(struct swap_cluster_info *ci,
				      unsigned int ci_off,
				      unsigned int count);
void rust_helper_swap_slot_try_free_extend(struct swap_cluster_info *ci);
int rust_helper_swap_slot_try_reclaim(struct swap_info_struct *si,
				      unsigned long offset);
int rust_helper_swap_slot_try_reclaim_unmapped(struct swap_info_struct *si,
					       unsigned long offset);
bool rust_helper_swap_slot_vm_full(void);
void rust_helper_swap_slot_schedule_reclaim(struct swap_info_struct *si);

long rust_helper_swap_slot_inuse_add(struct swap_info_struct *si,
				     unsigned int nr_entries);
long rust_helper_swap_slot_inuse_sub(struct swap_info_struct *si,
				     unsigned int nr_entries);
void rust_helper_swap_slot_remove_avail(struct swap_info_struct *si);
void rust_helper_swap_slot_add_avail(struct swap_info_struct *si);
void rust_helper_swap_slot_pages_add(unsigned int nr_entries);
void rust_helper_swap_slot_pages_sub(unsigned int nr_entries);
void rust_helper_swap_slot_range_cleanup(struct swap_info_struct *si,
					 unsigned long offset,
					 unsigned int nr_entries);
void rust_helper_swap_slot_free_barrier(void);

void rust_helper_swap_slot_move_cluster(struct swap_info_struct *si,
					struct swap_cluster_info *ci,
					unsigned int target,
					unsigned int order);
void rust_helper_swap_slot_schedule_discard(struct swap_info_struct *si,
					    struct swap_cluster_info *ci);
void rust_helper_swap_slot_free_cluster(struct swap_info_struct *si,
					struct swap_cluster_info *ci);

#endif /* CONFIG_RUST_SWAP_SLOT_STATE */

#ifdef CONFIG_SWAP_SLOT_STATE_KUNIT_TEST

#ifdef CONFIG_RUST_SWAP_SLOT_STATE
void rust_swap_slot_state_test_reset(void);
unsigned int rust_swap_slot_state_test_count(unsigned int stage);
unsigned int rust_swap_slot_state_test_failure_count(void);
void rust_swap_slot_state_test_fail_next(unsigned int stage);
#endif

unsigned int swap_slot_state_test_scan(struct swap_info_struct *si,
				       struct swap_cluster_info *ci,
				       struct folio *folio,
				       unsigned long offset);
void swap_slot_state_test_put(struct swap_cluster_info *ci,
			      unsigned int ci_off);
void swap_slot_state_test_release(struct swap_info_struct *si,
				  struct swap_cluster_info *ci,
				  unsigned int ci_start,
				  unsigned int nr_pages);
void swap_slot_state_test_put_cluster(struct swap_info_struct *si,
				      unsigned long offset, int nr);
void swap_slot_state_test_range_alloc(struct swap_info_struct *si,
				      unsigned int nr_entries);
void swap_slot_state_test_range_free(struct swap_info_struct *si,
				     unsigned long offset,
				     unsigned int nr_entries);

#endif /* CONFIG_SWAP_SLOT_STATE_KUNIT_TEST */

#endif /* _LINUX_SWAP_SLOT_STATE_RUST_H */
