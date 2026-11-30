/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Internal helpers for the native Rust filemap readahead state machine.
 */

#ifndef _LINUX_FILEMAP_READAHEAD_RUST_H
#define _LINUX_FILEMAP_READAHEAD_RUST_H

#include <linux/types.h>

struct address_space;
struct file_ra_state;
struct folio;
struct readahead_control;

#ifdef CONFIG_RUST_FILEMAP_READAHEAD

void rust_force_page_cache_ra_core(struct readahead_control *ractl,
				   unsigned long nr_to_read);
void rust_page_cache_sync_ra_core(struct readahead_control *ractl,
				  unsigned long req_count);
void rust_page_cache_async_ra_core(struct readahead_control *ractl,
				   struct folio *folio,
				   unsigned long req_count);

bool rust_ra_file_random(const struct readahead_control *ractl);
bool rust_ra_congested(void);
unsigned long rust_ra_io_pages(const struct address_space *mapping);
bool rust_ra_supported(const struct address_space *mapping);
void rust_ra_trace_sync(struct address_space *mapping, pgoff_t index,
			struct file_ra_state *ra, unsigned long req_count);
void rust_ra_trace_async(struct address_space *mapping, pgoff_t index,
			 struct file_ra_state *ra, unsigned long req_count);
bool rust_ra_folio_writeback(const struct folio *folio);
void rust_ra_folio_clear(struct folio *folio);
unsigned int rust_ra_folio_pages(const struct folio *folio);
pgoff_t rust_ra_prev_miss(struct address_space *mapping, pgoff_t index,
			  unsigned long max_pages);
pgoff_t rust_ra_next_miss(struct address_space *mapping, pgoff_t index,
			  unsigned long max_pages);
void rust_ra_do_pages(struct readahead_control *ractl, unsigned long nr_to_read,
		      unsigned long lookahead_size);
void rust_ra_order(struct readahead_control *ractl, struct file_ra_state *ra);

#endif /* CONFIG_RUST_FILEMAP_READAHEAD */

#endif /* _LINUX_FILEMAP_READAHEAD_RUST_H */
