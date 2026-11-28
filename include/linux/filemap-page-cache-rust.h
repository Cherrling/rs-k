/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for the native Rust page-cache policy.
 */

#ifndef _LINUX_FILEMAP_PAGE_CACHE_RUST_H
#define _LINUX_FILEMAP_PAGE_CACHE_RUST_H

#include <linux/pagemap.h>
#include <linux/types.h>

struct mem_cgroup;
struct mempolicy;

#define RUST_FILEMAP_FGP_ACCESSED	0x00000001U
#define RUST_FILEMAP_FGP_LOCK		0x00000002U
#define RUST_FILEMAP_FGP_CREAT		0x00000004U
#define RUST_FILEMAP_FGP_WRITE		0x00000008U
#define RUST_FILEMAP_FGP_NOFS		0x00000010U
#define RUST_FILEMAP_FGP_NOWAIT		0x00000020U
#define RUST_FILEMAP_FGP_FOR_MMAP	0x00000040U
#define RUST_FILEMAP_FGP_STABLE		0x00000080U
#define RUST_FILEMAP_FGP_DONTCACHE	0x00000100U
#define RUST_FILEMAP_FGP_ORDER_SHIFT	26U

#ifdef CONFIG_RUST_FILEMAP_PAGE_CACHE

bool rust_helper_filemap_folio_locked(struct folio *folio);
bool rust_helper_filemap_folio_swapbacked(struct folio *folio);
unsigned int rust_helper_filemap_folio_order(struct folio *folio);
long rust_helper_filemap_folio_nr_pages(struct folio *folio);
bool rust_helper_filemap_folio_contains(struct folio *folio, pgoff_t index);
struct address_space *rust_helper_filemap_folio_mapping(struct folio *folio);
void rust_helper_filemap_set_mapping_index(struct address_space *mapping,
					   struct folio *folio, pgoff_t index);
void rust_helper_filemap_clear_mapping(struct folio *folio);
bool rust_helper_filemap_folio_active(struct folio *folio);
bool rust_helper_filemap_folio_idle(struct folio *folio);
bool rust_helper_filemap_folio_dirty(struct folio *folio);
void rust_helper_filemap_folio_ref_add(struct folio *folio, long nr);
void rust_helper_filemap_folio_ref_sub(struct folio *folio, long nr);
void rust_helper_filemap_folio_set_locked(struct folio *folio);
void rust_helper_filemap_folio_clear_locked(struct folio *folio);
bool rust_helper_filemap_folio_trylock(struct folio *folio);
void rust_helper_filemap_folio_lock(struct folio *folio);
void rust_helper_filemap_folio_unlock(struct folio *folio);
void rust_helper_filemap_folio_put(struct folio *folio);
void rust_helper_filemap_folio_put_refs(struct folio *folio, long nr);
void rust_helper_filemap_folio_mark_accessed(struct folio *folio);
void rust_helper_filemap_folio_clear_idle(struct folio *folio);
void rust_helper_filemap_folio_set_referenced(struct folio *folio);
void rust_helper_filemap_folio_set_dropbehind(struct folio *folio);
bool rust_helper_filemap_folio_test_clear_dropbehind(struct folio *folio);
void rust_helper_filemap_folio_wait_stable(struct folio *folio);
void rust_helper_filemap_folio_add_lru(struct folio *folio);

unsigned int rust_helper_filemap_min_order(const struct address_space *mapping);
unsigned int rust_helper_filemap_max_order(const struct address_space *mapping);
bool rust_helper_filemap_kernel_file(const struct address_space *mapping);
bool rust_helper_filemap_shrinkable(const struct address_space *mapping);
bool rust_helper_filemap_can_writeback(struct address_space *mapping);
pgoff_t rust_helper_filemap_align_index(const struct address_space *mapping,
					pgoff_t index);

gfp_t rust_helper_filemap_mask_reclaim(gfp_t gfp);
gfp_t rust_helper_filemap_gfp_set_write(gfp_t gfp);
gfp_t rust_helper_filemap_gfp_clear_fs(gfp_t gfp);
gfp_t rust_helper_filemap_gfp_nowait(gfp_t gfp);
gfp_t rust_helper_filemap_gfp_noretry_nowarn(gfp_t gfp);
bool rust_helper_filemap_gfp_write(gfp_t gfp);

struct mem_cgroup *rust_helper_filemap_set_root_memcg(void);
void rust_helper_filemap_restore_memcg(struct mem_cgroup *memcg);
int rust_helper_filemap_charge_folio(struct folio *folio, gfp_t gfp);
void rust_helper_filemap_uncharge_folio(struct folio *folio);

int rust_helper_filemap_store_folio(struct address_space *mapping,
				    struct folio *folio, pgoff_t index,
				    gfp_t gfp, void **shadowp);
void rust_helper_filemap_trace_add(struct folio *folio);
void rust_helper_filemap_trace_delete(struct folio *folio);
void rust_helper_filemap_unaccount_folio(struct address_space *mapping,
					 struct folio *folio);
void rust_helper_filemap_delete_folio(struct address_space *mapping,
				      struct folio *folio, void *shadow);
void rust_helper_filemap_workingset_refault(struct folio *folio, void *shadow);
void rust_helper_filemap_kernel_file_add(struct folio *folio);
void rust_helper_filemap_dropbehind_cleanup(struct address_space *mapping,
					    struct folio *folio);

void rust_helper_filemap_remove_lock(struct address_space *mapping);
void rust_helper_filemap_remove_unlock(struct address_space *mapping);
void rust_helper_filemap_remove_host_unlock(struct address_space *mapping);
void rust_helper_filemap_inode_lru_add(struct address_space *mapping);
void rust_helper_filemap_free_callback(struct address_space *mapping,
				       struct folio *folio);

void *rust_helper_filemap_get_entry(struct address_space *mapping,
				    pgoff_t index);
bool rust_helper_filemap_entry_is_value(const void *entry);
bool rust_helper_filemap_is_error(const void *value);
struct folio *rust_helper_filemap_alloc_folio(gfp_t gfp, unsigned int order,
					      struct mempolicy *policy);
void rust_helper_filemap_warn_missing_lock(void);
void rust_helper_filemap_warn_active(struct folio *folio);
void rust_helper_filemap_bug(void);

#ifdef CONFIG_FILEMAP_PAGE_CACHE_KUNIT_TEST
#define RUST_FILEMAP_TEST_FAIL_ADD		1
#define RUST_FILEMAP_TEST_FAIL_STORE		2

bool rust_helper_filemap_test_fail(unsigned int stage);
void rust_filemap_test_fail_next(unsigned int stage);
unsigned int rust_filemap_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_FILEMAP_PAGE_CACHE */

#endif /* _LINUX_FILEMAP_PAGE_CACHE_RUST_H */
