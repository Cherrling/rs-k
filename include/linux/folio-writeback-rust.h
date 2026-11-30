/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Internal helpers for the native Rust folio dirty and writeback state.
 */

#ifndef _LINUX_FOLIO_WRITEBACK_RUST_H
#define _LINUX_FOLIO_WRITEBACK_RUST_H

#include <linux/backing-dev-defs.h>
#include <linux/types.h>

struct address_space;
struct bdi_writeback;
struct folio;
struct writeback_control;

#ifdef CONFIG_RUST_FOLIO_WRITEBACK

struct folio_writeback_xa_lock {
	unsigned long flags;
};

struct folio_writeback_cookie {
	struct wb_lock_cookie cookie;
};

enum folio_writeback_branch {
	FOLIO_WRITEBACK_BRANCH_MARK_CALLBACK = 1 << 0,
	FOLIO_WRITEBACK_BRANCH_MARK_NOOP = 1 << 1,
	FOLIO_WRITEBACK_BRANCH_CLEAN_ACCOUNTED = 1 << 2,
	FOLIO_WRITEBACK_BRANCH_START_TAGS = 1 << 3,
	FOLIO_WRITEBACK_BRANCH_CLEAR_DIRTY_TAG = 1 << 4,
	FOLIO_WRITEBACK_BRANCH_CLEAR_TOWRITE = 1 << 5,
};

bool rust_folio_mark_dirty_core(struct folio *folio);
bool rust_folio_mark_dirty_lock_core(struct folio *folio);
bool rust_folio_redirty_for_writepage_core(struct writeback_control *wbc,
					   struct folio *folio);
void rust_folio_cancel_dirty_core(struct folio *folio);
bool rust_folio_clear_dirty_for_io_core(struct folio *folio);
void rust_folio_start_writeback_core(struct folio *folio, bool keep_write);
bool __folio_end_writeback(struct folio *folio);

struct address_space *
rust_helper_folio_writeback_mapping(const struct folio *folio);
long rust_helper_folio_writeback_nr_pages(const struct folio *folio);
unsigned long rust_helper_folio_writeback_index(const struct folio *folio);
bool rust_folio_wb_can_writeback(struct address_space *mapping);
bool rust_folio_wb_uses_tags(const struct address_space *mapping);

bool rust_helper_folio_writeback_test_reclaim(const struct folio *folio);
void rust_helper_folio_writeback_clear_reclaim(struct folio *folio);
bool rust_helper_folio_writeback_test_dirty(const struct folio *folio);
bool rust_helper_folio_writeback_test_clear_dirty(struct folio *folio);
void rust_helper_folio_writeback_clear_dirty(struct folio *folio);
bool rust_helper_folio_writeback_test_writeback(const struct folio *folio);
void rust_helper_folio_writeback_set_writeback(struct folio *folio);
bool rust_helper_folio_writeback_locked(const struct folio *folio);
bool rust_helper_folio_writeback_uptodate(const struct folio *folio);
bool rust_helper_folio_writeback_swapcache(const struct folio *folio);
bool rust_folio_wb_shmem(const struct address_space *mapping);

void rust_helper_folio_writeback_lock_folio(struct folio *folio);
void rust_helper_folio_writeback_unlock_folio(struct folio *folio);
bool rust_helper_folio_writeback_mkclean(struct folio *folio);
bool rust_helper_folio_writeback_dirty_folio(struct address_space *mapping,
					     struct folio *folio);
bool rust_helper_folio_writeback_noop_dirty_folio(struct folio *folio);
bool rust_folio_wb_filemap_dirty(struct address_space *mapping,
				 struct folio *folio);

void rust_helper_folio_writeback_xa_lock(struct address_space *mapping,
					 struct folio_writeback_xa_lock *lock);
void rust_folio_wb_xa_unlock(struct address_space *mapping,
			     const struct folio_writeback_xa_lock *lock);
bool rust_helper_folio_writeback_mapping_live(struct folio *folio);
void rust_helper_folio_writeback_warn_swapcache(void);
void rust_helper_folio_writeback_warn_not_uptodate(void);
void rust_helper_folio_writeback_account_dirtied(struct address_space *mapping,
						 struct folio *folio);
void rust_helper_folio_writeback_set_xa_mark(struct address_space *mapping,
					     unsigned long index,
					     unsigned int mark);
void rust_helper_folio_writeback_clear_xa_mark(struct address_space *mapping,
					       unsigned long index,
					       unsigned int mark);
bool rust_folio_wb_mapping_tagged(const struct address_space *mapping,
				  unsigned int mark);

struct bdi_writeback *
rust_helper_folio_writeback_wb_begin(struct address_space *mapping,
				     struct folio_writeback_cookie *cookie);
void rust_helper_folio_writeback_wb_end(struct address_space *mapping,
					struct folio_writeback_cookie *cookie);
void rust_helper_folio_writeback_account_cleaned(struct folio *folio,
						 struct bdi_writeback *wb);
void rust_helper_folio_writeback_account_cleared_io(struct folio *folio,
						    struct bdi_writeback *wb);
void rust_helper_folio_writeback_adjust_redirty(struct folio *folio,
						struct bdi_writeback *wb,
						long nr_pages);
void rust_helper_folio_writeback_wbc_skip(struct writeback_control *wbc,
					  long nr_pages);

void rust_helper_folio_writeback_start_account(struct address_space *mapping,
					       struct folio *folio,
					       bool on_wblist);
void rust_helper_folio_writeback_start_stats(struct folio *folio);
void rust_helper_folio_writeback_end_account(struct address_space *mapping,
					     struct folio *folio);
void rust_helper_folio_writeback_end_stats(struct folio *folio);
bool rust_helper_folio_writeback_xor_writeback(struct folio *folio);
int rust_helper_folio_writeback_make_accessible(struct folio *folio);
void rust_helper_folio_writeback_vm_bug_if(bool condition, struct folio *folio);

void rust_helper_folio_writeback_rotate_reclaimable(struct folio *folio);
void rust_helper_folio_writeback_wake(struct folio *folio);
void rust_helper_folio_writeback_acct_reclaim(struct folio *folio);

#ifdef CONFIG_FOLIO_WRITEBACK_KUNIT_TEST
unsigned int rust_folio_writeback_test_branch_mask(bool has_mapping,
						   bool can_writeback,
						   bool use_tags, bool dirty,
						   bool keep_write);
#endif

#endif /* CONFIG_RUST_FOLIO_WRITEBACK */

#endif /* _LINUX_FOLIO_WRITEBACK_RUST_H */
