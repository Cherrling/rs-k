/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for native folio page-cache state.
 */

#ifndef _LINUX_FOLIO_PAGE_CACHE_STATE_RUST_H
#define _LINUX_FOLIO_PAGE_CACHE_STATE_RUST_H

#include <linux/compiler_types.h>
#include <linux/types.h>

struct address_space;
struct folio;
struct inode;

#ifdef CONFIG_RUST_FOLIO_PAGE_CACHE_STATE

bool mapping_large_folio_support(const struct address_space *mapping);
bool mapping_pmd_folio_support(const struct address_space *mapping);
size_t mapping_max_folio_size(const struct address_space *mapping);
struct address_space *folio_mapping(const struct folio *folio);
struct address_space *folio_flush_mapping(struct folio *folio);
struct inode *folio_inode(struct folio *folio);

#define RUST_FOLIO_PAGE_CACHE_STATE_STAGE_MAPPING 0
#define RUST_FOLIO_PAGE_CACHE_STATE_STAGE_FLUSH 1
#define RUST_FOLIO_PAGE_CACHE_STATE_STAGE_INODE 2
#define RUST_FOLIO_PAGE_CACHE_STATE_STAGE_LARGE 3
#define RUST_FOLIO_PAGE_CACHE_STATE_STAGE_PMD 4
#define RUST_FOLIO_PAGE_CACHE_STATE_STAGE_MAX_SIZE 5
#define RUST_FOLIO_PAGE_CACHE_STATE_STAGE_COUNT 6

#ifdef CONFIG_FOLIO_PAGE_CACHE_STATE_KUNIT_TEST

void rust_folio_page_cache_state_test_reset(void);
unsigned int rust_folio_page_cache_state_test_count(unsigned int stage);

#endif /* CONFIG_FOLIO_PAGE_CACHE_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_FOLIO_PAGE_CACHE_STATE */

#endif /* _LINUX_FOLIO_PAGE_CACHE_STATE_RUST_H */
