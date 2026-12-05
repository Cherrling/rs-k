/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust slab object layout state.
 */

#ifndef _LINUX_SLAB_OBJECT_LAYOUT_STATE_RUST_H
#define _LINUX_SLAB_OBJECT_LAYOUT_STATE_RUST_H

#include <linux/types.h>

struct kmem_cache;
struct slab;

#define RUST_SLAB_LAYOUT_TEST_FAIL_SENSITIVE_RELEASE 1
#define RUST_SLAB_LAYOUT_TEST_FAIL_NOLOCK_START 2
#define RUST_SLAB_LAYOUT_TEST_FAIL_BULK_START 3
#define RUST_SLAB_LAYOUT_STATE_UP 2

/*
 * C-private detached freelist state transferred to Rust between two calls
 * into the SLUB freelist builder.
 */
struct rust_slab_detached_freelist {
	struct slab *slab;
	void *tail;
	void *freelist;
	int cnt;
	struct kmem_cache *s;
};

#ifdef CONFIG_RUST_SLAB_OBJECT_LAYOUT_STATE

unsigned int rust_helper_slab_layout_state(void);
size_t rust_helper_slab_layout_ksize(const void *object);
void rust_helper_slab_layout_kasan_unpoison(const void *object, size_t size);
void rust_helper_slab_layout_memzero_explicit(void *object, size_t size);

bool rust_helper_slab_layout_is_zero_or_null(const void *object);
struct slab *rust_helper_slab_layout_virt_to_slab(const void *object);
struct kmem_cache *rust_helper_slab_layout_slab_cache(const struct slab *slab);
void rust_helper_slab_layout_warn_large_kmalloc(void);
void rust_helper_slab_layout_memcg_free(struct kmem_cache *s, struct slab *slab,
					void **objects);
void rust_helper_slab_layout_alloc_tag_free(struct kmem_cache *s,
					    struct slab *slab, void **objects);
bool rust_helper_slab_layout_slab_free_hook(struct kmem_cache *s, void *object,
					    bool init);
void rust_helper_slab_layout_kmsan_free(struct kmem_cache *s, void *object);
bool rust_helper_slab_layout_kasan_pre_free(struct kmem_cache *s, void *object);
void rust_helper_slab_layout_kasan_free_noquarantine(struct kmem_cache *s,
						     void *object);
bool rust_helper_slab_layout_can_free_to_pcs(struct slab *slab);
bool rust_helper_slab_layout_free_to_pcs(struct kmem_cache *s, void *object,
					 bool allow_spin);
void rust_helper_slab_layout_defer_free(struct kmem_cache *s, void *object);

bool rust_helper_slab_layout_cache_has_sheaves(struct kmem_cache *s);
bool rust_helper_slab_layout_want_init_on_free(struct kmem_cache *s);
unsigned int rust_helper_slab_layout_free_to_pcs_batch(struct kmem_cache *s,
						       size_t size,
						       void **objects);
void rust_helper_slab_layout_free_backend_bulk(struct kmem_cache *s,
					       size_t size, void **objects);
void rust_helper_slab_layout_stat_free_slowpath(struct kmem_cache *s,
						size_t objects);
size_t rust_helper_slab_layout_build_detached_freelist(
	struct kmem_cache *s, size_t size, void **objects,
	struct rust_slab_detached_freelist *detached);
void rust_helper_slab_layout_slab_free_bulk(struct kmem_cache *s,
					    struct slab *slab, void *head,
					    void *tail, void **objects,
					    int count, unsigned long caller);

#ifdef CONFIG_SLAB_OBJECT_LAYOUT_STATE_KUNIT_TEST

bool rust_helper_slab_layout_test_failure(unsigned int stage);
void rust_slab_layout_test_fail_next(unsigned int stage);
void rust_slab_layout_test_reset(void);
unsigned int rust_slab_layout_test_failure_count(void);

#endif

#endif /* CONFIG_RUST_SLAB_OBJECT_LAYOUT_STATE */

#endif /* _LINUX_SLAB_OBJECT_LAYOUT_STATE_RUST_H */
