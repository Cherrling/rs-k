// SPDX-License-Identifier: GPL-2.0-only

#include <linux/dax.h>
#include <linux/folio_batch.h>
#include <linux/fs.h>
#include <linux/mm.h>
#include <linux/mm_inline.h>
#include <linux/pagemap.h>
#include <linux/page-flags.h>
#include <linux/reclaim-migration-writeback-state-rust-helpers.h>
#include <linux/suspend.h>
#include <linux/swap.h>
#include <linux/vmstat.h>

#include "internal.h"
#include "swap.h"

void rust_helper_reclaim_assert_owner(struct address_space *mapping,
				      struct folio *folio)
{
	BUG_ON(!folio_test_locked(folio));
	BUG_ON(mapping != folio_mapping(folio));
}

void rust_helper_reclaim_assert_locked(struct folio *folio)
{
	VM_BUG_ON_FOLIO(!folio_test_locked(folio), folio);
}

bool rust_helper_reclaim_is_swapcache(const struct folio *folio)
{
	return folio_test_swapcache(folio);
}

bool rust_helper_reclaim_is_writeback(const struct folio *folio)
{
	return folio_test_writeback(folio);
}

bool rust_helper_reclaim_pm_suspended_storage(void)
{
	return pm_suspended_storage();
}

void *rust_helper_reclaim_lock_swap_cluster(const struct folio *folio)
{
#ifdef CONFIG_SWAP
	return swap_cluster_get_and_lock_irq(folio);
#else
	(void)folio;
	return NULL;
#endif
}

void rust_helper_reclaim_unlock_swap_cluster(void *cluster)
{
	swap_cluster_unlock_irq(cluster);
}

void rust_helper_reclaim_lock_pagecache(struct address_space *mapping)
{
	spin_lock(&mapping->host->i_lock);
	xa_lock_irq(&mapping->i_pages);
}

void rust_helper_reclaim_unlock_xarray(struct address_space *mapping)
{
	xa_unlock_irq(&mapping->i_pages);
}

void rust_helper_reclaim_unlock_inode(struct address_space *mapping)
{
	spin_unlock(&mapping->host->i_lock);
}

int rust_helper_reclaim_expected_refcount(const struct folio *folio)
{
	return 1 + folio_nr_pages(folio);
}

bool rust_helper_reclaim_ref_freeze(struct folio *folio, int count)
{
	return folio_ref_freeze(folio, count);
}

void rust_helper_reclaim_ref_unfreeze(struct folio *folio, int count)
{
	folio_ref_unfreeze(folio, count);
}

bool rust_helper_reclaim_test_dirty(const struct folio *folio)
{
	return folio_test_dirty(folio);
}

bool rust_helper_reclaim_mapping_exiting(const struct address_space *mapping)
{
	return mapping_exiting(mapping);
}

bool rust_helper_reclaim_folio_is_file_lru(const struct folio *folio)
{
	return folio_is_file_lru(folio);
}

bool rust_helper_reclaim_dax_mapping(const struct address_space *mapping)
{
	return dax_mapping((struct address_space *)mapping);
}

void *rust_helper_reclaim_workingset_eviction(struct folio *folio,
					      struct mem_cgroup *memcg)
{
	return workingset_eviction(folio, memcg);
}

void rust_helper_reclaim_del_swap_cache(void *cluster, struct folio *folio,
					void *shadow)
{
	__swap_cache_del_folio(cluster, folio, folio->swap, shadow, true);
}

void rust_helper_reclaim_filemap_remove(struct folio *folio, void *shadow)
{
	__filemap_remove_folio(folio, shadow);
}

bool rust_helper_reclaim_mapping_shrinkable(const struct address_space *mapping)
{
	return mapping_shrinkable(mapping);
}

void rust_helper_reclaim_inode_lru_add(struct address_space *mapping)
{
	inode_lru_list_add(mapping->host);
}

void rust_helper_reclaim_call_free_folio(struct address_space *mapping,
					 struct folio *folio)
{
	void (*free_folio)(struct folio *) = mapping->a_ops->free_folio;

	if (free_folio)
		free_folio(folio);
}

long rust_helper_reclaim_nr_pages(const struct folio *folio)
{
	return folio_nr_pages(folio);
}

unsigned int rust_helper_reclaim_batch_count(const struct folio_batch *fbatch)
{
	return folio_batch_count(fbatch);
}

struct folio *rust_helper_reclaim_batch_folio(const struct folio_batch *fbatch,
					      unsigned int index)
{
	return fbatch->folios[index];
}

int rust_helper_reclaim_int_nr_pages(const struct folio *folio)
{
	return folio_nr_pages(folio);
}

bool rust_helper_reclaim_test_clear_lru(struct folio *folio)
{
	return folio_test_clear_lru(folio);
}

void *rust_helper_reclaim_lruvec_relock_irq(struct folio *folio, void *lruvec)
{
	return folio_lruvec_relock_irq(folio, lruvec);
}

bool rust_helper_reclaim_folio_evictable(struct folio *folio)
{
	return folio_evictable(folio);
}

bool rust_helper_reclaim_test_unevictable(const struct folio *folio)
{
	return folio_test_unevictable(folio);
}

void rust_helper_reclaim_lruvec_del_folio(void *lruvec, struct folio *folio)
{
	lruvec_del_folio(lruvec, folio);
}

void rust_helper_reclaim_lruvec_add_folio(void *lruvec, struct folio *folio)
{
	lruvec_add_folio(lruvec, folio);
}

void rust_helper_reclaim_clear_unevictable(struct folio *folio)
{
	folio_clear_unevictable(folio);
}

void rust_helper_reclaim_set_lru(struct folio *folio)
{
	folio_set_lru(folio);
}

void rust_helper_reclaim_count_lruvec_events(unsigned long scanned,
					     unsigned long rescued)
{
	__count_vm_events(UNEVICTABLE_PGRESCUED, rescued);
	__count_vm_events(UNEVICTABLE_PGSCANNED, scanned);
}

void rust_helper_reclaim_count_scan_event(unsigned long scanned)
{
	count_vm_events(UNEVICTABLE_PGSCANNED, scanned);
}

void rust_helper_reclaim_lruvec_unlock_irq(void *lruvec)
{
	lruvec_unlock_irq(lruvec);
}

bool rust_helper_reclaim_folio_maybe_swapped(struct folio *folio)
{
#ifdef CONFIG_SWAP
	return folio_maybe_swapped(folio);
#else
	(void)folio;
	return false;
#endif
}

void rust_helper_reclaim_swap_cache_del_folio(struct folio *folio)
{
#ifdef CONFIG_SWAP
	swap_cache_del_folio(folio);
#else
	(void)folio;
#endif
}

void rust_helper_reclaim_set_dirty(struct folio *folio)
{
	folio_set_dirty(folio);
}
