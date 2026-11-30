/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust slab object free.
 */

#ifndef _LINUX_SLAB_OBJECT_FREE_RUST_H
#define _LINUX_SLAB_OBJECT_FREE_RUST_H

#include <linux/mm_types.h>
#include <linux/slab.h>

#define RUST_SLAB_FREE_TEST_FAIL_SLAB 1
#define RUST_SLAB_FREE_TEST_FAIL_LARGE 2

#ifdef CONFIG_RUST_SLAB_OBJECT_FREE

struct slab *rust_helper_slab_free_virt_to_slab(const void *object);
struct kmem_cache *rust_helper_slab_free_slab_cache(const struct slab *slab);
bool rust_helper_slab_free_requires_validation(struct kmem_cache *s);
bool rust_helper_slab_free_is_zero_or_null(const void *object);
struct page *rust_helper_slab_free_virt_to_page(const void *object);
struct slab *rust_helper_slab_free_page_slab(const struct page *page);
void rust_helper_slab_free_slab_object(struct kmem_cache *s, struct slab *slab,
				       void *object, unsigned long caller);
void rust_helper_slab_free_large(struct page *page, void *object);
void rust_helper_slab_free_warn_bad(struct kmem_cache *s, void *object);
void rust_helper_slab_free_trace_cache(unsigned long caller, void *object,
				       struct kmem_cache *s);
void rust_helper_slab_free_trace_kfree(unsigned long caller,
				       const void *object);

#ifdef CONFIG_SLAB_OBJECT_FREE_KUNIT_TEST

bool rust_helper_slab_free_test_failure(unsigned int stage);
void rust_slab_free_test_fail_next(unsigned int stage);
void rust_slab_free_test_reset(void);
unsigned int rust_slab_free_test_failure_count(void);
unsigned long rust_slab_free_test_last_caller(void);

#endif

#endif /* CONFIG_RUST_SLAB_OBJECT_FREE */

#endif /* _LINUX_SLAB_OBJECT_FREE_RUST_H */
