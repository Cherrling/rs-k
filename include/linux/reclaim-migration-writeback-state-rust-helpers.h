/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for native reclaim, migration, and swap-release state.
 */

#ifndef _LINUX_RECLAIM_MIGRATION_WRITEBACK_STATE_RUST_HELPERS_H
#define _LINUX_RECLAIM_MIGRATION_WRITEBACK_STATE_RUST_HELPERS_H

#include <linux/reclaim-migration-writeback-state-rust.h>

#ifdef CONFIG_RUST_RECLAIM_MIGRATION_WRITEBACK_STATE

struct folio_batch;

void rust_helper_reclaim_assert_owner(struct address_space *mapping,
				      struct folio *folio);
void rust_helper_reclaim_assert_locked(struct folio *folio);
bool rust_helper_reclaim_is_swapcache(const struct folio *folio);
bool rust_helper_reclaim_is_writeback(const struct folio *folio);
bool rust_helper_reclaim_pm_suspended_storage(void);
void *rust_helper_reclaim_lock_swap_cluster(const struct folio *folio);
void rust_helper_reclaim_unlock_swap_cluster(void *cluster);
void rust_helper_reclaim_lock_pagecache(struct address_space *mapping);
void rust_helper_reclaim_unlock_xarray(struct address_space *mapping);
void rust_helper_reclaim_unlock_inode(struct address_space *mapping);
int rust_helper_reclaim_expected_refcount(const struct folio *folio);
bool rust_helper_reclaim_ref_freeze(struct folio *folio, int count);
void rust_helper_reclaim_ref_unfreeze(struct folio *folio, int count);
bool rust_helper_reclaim_test_dirty(const struct folio *folio);
bool rust_helper_reclaim_mapping_exiting(const struct address_space *mapping);
bool rust_helper_reclaim_folio_is_file_lru(const struct folio *folio);
bool rust_helper_reclaim_dax_mapping(const struct address_space *mapping);
void *rust_helper_reclaim_workingset_eviction(struct folio *folio,
					      struct mem_cgroup *memcg);
void rust_helper_reclaim_del_swap_cache(void *cluster, struct folio *folio,
					void *shadow);
void rust_helper_reclaim_filemap_remove(struct folio *folio, void *shadow);
bool rust_helper_reclaim_mapping_shrinkable(const struct address_space *mapping);
void rust_helper_reclaim_inode_lru_add(struct address_space *mapping);
void rust_helper_reclaim_call_free_folio(struct address_space *mapping,
					 struct folio *folio);
long rust_helper_reclaim_nr_pages(const struct folio *folio);

unsigned int rust_helper_reclaim_batch_count(const struct folio_batch *fbatch);
struct folio *rust_helper_reclaim_batch_folio(const struct folio_batch *fbatch,
					      unsigned int index);
int rust_helper_reclaim_int_nr_pages(const struct folio *folio);
bool rust_helper_reclaim_test_clear_lru(struct folio *folio);
void *rust_helper_reclaim_lruvec_relock_irq(struct folio *folio, void *lruvec);
bool rust_helper_reclaim_folio_evictable(struct folio *folio);
bool rust_helper_reclaim_test_unevictable(const struct folio *folio);
void rust_helper_reclaim_lruvec_del_folio(void *lruvec, struct folio *folio);
void rust_helper_reclaim_lruvec_add_folio(void *lruvec, struct folio *folio);
void rust_helper_reclaim_clear_unevictable(struct folio *folio);
void rust_helper_reclaim_set_lru(struct folio *folio);
void rust_helper_reclaim_count_lruvec_events(unsigned long scanned,
					     unsigned long rescued);
void rust_helper_reclaim_count_scan_event(unsigned long scanned);
void rust_helper_reclaim_lruvec_unlock_irq(void *lruvec);

bool rust_helper_reclaim_folio_maybe_swapped(struct folio *folio);
void rust_helper_reclaim_swap_cache_del_folio(struct folio *folio);
void rust_helper_reclaim_set_dirty(struct folio *folio);

#endif /* CONFIG_RUST_RECLAIM_MIGRATION_WRITEBACK_STATE */

#endif /* _LINUX_RECLAIM_MIGRATION_WRITEBACK_STATE_RUST_HELPERS_H */
