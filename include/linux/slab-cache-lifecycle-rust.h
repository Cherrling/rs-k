/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust slab cache lifecycle.
 */

#ifndef _LINUX_SLAB_CACHE_LIFECYCLE_RUST_H
#define _LINUX_SLAB_CACHE_LIFECYCLE_RUST_H

#include <linux/slab.h>
#include <linux/types.h>

#define RUST_SLAB_TEST_FAIL_CREATE_NAME 1
#define RUST_SLAB_TEST_FAIL_CREATE_CACHE 2
#define RUST_SLAB_TEST_FAIL_DESTROY_EARLY 3
#define RUST_SLAB_TEST_FAIL_SHRINK 4

#ifdef CONFIG_RUST_SLAB_CACHE_LIFECYCLE

void rust_helper_slab_cache_lock(void);
void rust_helper_slab_cache_unlock(void);
slab_flags_t rust_helper_slab_debug_flags(void);
slab_flags_t rust_helper_slab_store_user_flag(void);
void rust_helper_slab_enable_debug(void);
void rust_helper_slab_init_stack_depot(void);
slab_flags_t rust_helper_slab_permitted_flags(void);
slab_flags_t rust_helper_slab_no_merge_flag(void);
slab_flags_t rust_helper_slab_may_account_flag(void);
slab_flags_t rust_helper_slab_panic_flag(void);
slab_flags_t rust_helper_slab_typesafe_by_rcu_flag(void);
slab_flags_t rust_helper_slab_hwcache_align_flag(void);
slab_flags_t rust_helper_slab_never_merge_flags(void);
slab_flags_t rust_helper_slab_merge_same_flags(void);
bool rust_helper_slab_memcg_kmem_disabled(void);
bool rust_helper_slab_in_interrupt(void);
unsigned int rust_helper_slab_kmalloc_max_size(void);
bool rust_helper_slab_name_is_duplicate(const char *name);
bool rust_helper_slab_name_has_space(const char *name);
void rust_helper_slab_sanity_error(const char *name);
void rust_helper_slab_warn_duplicate_name(const char *name);
void rust_helper_slab_warn_name_space(const char *name);
void rust_helper_slab_warn_usercopy(void);
bool rust_helper_slab_merge_disabled(void);
slab_flags_t rust_helper_slab_adjust_flags(slab_flags_t flags,
					   const char *name);
unsigned int rust_helper_slab_cache_line_size(void);
unsigned int rust_helper_slab_arch_minalign(void);
bool rust_helper_slab_freeptr_alignment_valid(unsigned int offset);

struct kmem_cache *rust_helper_slab_cache_last(void);
struct kmem_cache *rust_helper_slab_cache_prev(struct kmem_cache *s);
slab_flags_t rust_helper_slab_cache_flags(const struct kmem_cache *s);
unsigned int rust_helper_slab_cache_size(const struct kmem_cache *s);
unsigned int rust_helper_slab_cache_object_size(const struct kmem_cache *s);
unsigned int rust_helper_slab_cache_inuse(const struct kmem_cache *s);
unsigned int rust_helper_slab_cache_usersize(const struct kmem_cache *s);
int rust_helper_slab_cache_refcount(const struct kmem_cache *s);
bool rust_helper_slab_cache_ctor_present(const struct kmem_cache *s);
int rust_helper_slab_sysfs_alias(struct kmem_cache *s, const char *name);
void rust_helper_slab_warn_alias(const char *name);
void rust_helper_slab_cache_add_ref(struct kmem_cache *s);
void rust_helper_slab_cache_set_object_size(struct kmem_cache *s,
					    unsigned int size);
void rust_helper_slab_cache_set_inuse(struct kmem_cache *s, unsigned int size);

const char *rust_helper_slab_strdup_name(const char *name);
void rust_helper_slab_free_name(const char *name);
struct kmem_cache *rust_helper_slab_cache_meta_alloc(void);
void rust_helper_slab_cache_meta_free(struct kmem_cache *s);
int rust_helper_slab_cache_do_create(struct kmem_cache *s, const char *name,
				     unsigned int size,
				     struct kmem_cache_args *args,
				     slab_flags_t flags);
void rust_helper_slab_cache_publish(struct kmem_cache *s);
void __noreturn rust_helper_slab_create_panic(const char *name, int error);
void rust_helper_slab_create_warn(const char *name, int error);

bool rust_helper_slab_cache_valid(const struct kmem_cache *s);
void rust_helper_slab_kvfree_rcu_barrier(const struct kmem_cache *s);
bool rust_helper_slab_rcu_debug_barrier_needed(const struct kmem_cache *s);
void rust_helper_slab_rcu_barrier(void);
void rust_helper_slab_deferred_work_barrier(void);
void rust_helper_slab_cpus_read_lock(void);
void rust_helper_slab_cpus_read_unlock(void);
int rust_helper_slab_cache_drop_ref(struct kmem_cache *s);
void rust_helper_slab_kasan_cache_shutdown(struct kmem_cache *s);
int rust_helper_slab_cache_backend_shutdown(struct kmem_cache *s);
void rust_helper_slab_cache_busy_warn(const struct kmem_cache *s, int error);
void rust_helper_slab_cache_unlink(struct kmem_cache *s);
bool rust_helper_slab_state_is_full(void);
void rust_helper_slab_sysfs_unlink(struct kmem_cache *s);
void rust_helper_slab_debugfs_release(struct kmem_cache *s);
void rust_helper_slab_cache_release(struct kmem_cache *s, bool sysfs_ready);
int rust_helper_slab_cache_shrink_impl(struct kmem_cache *s);

#ifdef CONFIG_SLAB_CACHE_LIFECYCLE_KUNIT_TEST

bool rust_helper_slab_test_failure(unsigned int stage);
void rust_slab_test_fail_next(unsigned int stage);
void rust_slab_test_reset(void);
unsigned int rust_slab_test_failure_count(void);
bool rust_helper_slab_test_merge_enabled(void);

#endif

#endif /* CONFIG_RUST_SLAB_CACHE_LIFECYCLE */

#endif /* _LINUX_SLAB_CACHE_LIFECYCLE_RUST_H */
