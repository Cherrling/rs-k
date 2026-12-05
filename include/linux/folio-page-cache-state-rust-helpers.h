/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for native folio page-cache state.
 */

#ifndef _LINUX_FOLIO_PAGE_CACHE_STATE_RUST_HELPERS_H
#define _LINUX_FOLIO_PAGE_CACHE_STATE_RUST_HELPERS_H

#include <linux/folio-page-cache-state-rust.h>

#ifdef CONFIG_RUST_FOLIO_PAGE_CACHE_STATE

bool rust_helper_folio_page_cache_is_slab(const struct folio *folio);
bool rust_helper_folio_page_cache_is_swapcache(const struct folio *folio);
struct address_space *
rust_helper_folio_page_cache_raw_mapping(const struct folio *folio);
struct address_space *
rust_helper_folio_page_cache_swap_mapping(const struct folio *folio);
struct inode *
rust_helper_folio_page_cache_mapping_host(const struct address_space *mapping);
unsigned int
rust_helper_folio_page_cache_max_order(const struct address_space *mapping);
unsigned int
rust_helper_folio_page_cache_min_order(const struct address_space *mapping);
void rust_helper_folio_page_cache_warn_large_anon(
	const struct address_space *mapping);

#ifdef CONFIG_TRANSPARENT_HUGEPAGE

unsigned int rust_helper_folio_page_cache_pmd_order(void);
void rust_helper_folio_page_cache_warn_pmd_anon(
	const struct address_space *mapping);

#endif /* CONFIG_TRANSPARENT_HUGEPAGE */

#endif /* CONFIG_RUST_FOLIO_PAGE_CACHE_STATE */

#endif /* _LINUX_FOLIO_PAGE_CACHE_STATE_RUST_HELPERS_H */
