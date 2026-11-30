/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust slab object allocation.
 */

#ifndef _LINUX_SLAB_OBJECT_ALLOC_RUST_H
#define _LINUX_SLAB_OBJECT_ALLOC_RUST_H

#include <linux/slab.h>
#include <linux/types.h>

#define RUST_SLAB_ALLOC_TEST_FAIL_OBJECT 1
#define RUST_SLAB_ALLOC_TEST_FAIL_LARGE 2

#ifdef CONFIG_RUST_SLAB_OBJECT_ALLOC

void *rust_helper_slab_alloc_object(struct kmem_cache *s, gfp_t flags, int node,
				    size_t orig_size, unsigned long caller,
				    unsigned int alloc_flags,
				    struct list_lru *lru);
struct kmem_cache *
rust_helper_slab_kmalloc_cache(DECL_KMALLOC_PARAMS(size, b, token), gfp_t flags,
			       unsigned int alloc_flags);
void *rust_helper_slab_kasan_kmalloc(struct kmem_cache *s, void *object,
				     size_t size, gfp_t flags);
void rust_helper_slab_trace_cache_alloc(unsigned long caller, void *object,
					struct kmem_cache *s, gfp_t flags,
					int node);
void rust_helper_slab_trace_kmalloc(unsigned long caller, void *object,
				    size_t size, size_t alloc_size, gfp_t flags,
				    int node);
unsigned int
rust_helper_slab_alloc_cache_object_size(const struct kmem_cache *s);
unsigned int rust_helper_slab_alloc_cache_size(const struct kmem_cache *s);
unsigned int rust_helper_slab_alloc_default_flags(void);
size_t rust_helper_slab_kmalloc_max_cache_size(void);
size_t rust_helper_slab_large_alloc_size(size_t size);
void *rust_helper_slab_zero_size_ptr(void);

#ifdef CONFIG_SLAB_OBJECT_ALLOC_KUNIT_TEST

bool rust_helper_slab_alloc_test_failure(unsigned int stage);
void rust_slab_alloc_test_fail_next(unsigned int stage);
void rust_slab_alloc_test_reset(void);
unsigned int rust_slab_alloc_test_failure_count(void);
unsigned long rust_slab_alloc_test_last_caller(void);

#endif

#endif /* CONFIG_RUST_SLAB_OBJECT_ALLOC */

#endif /* _LINUX_SLAB_OBJECT_ALLOC_RUST_H */
