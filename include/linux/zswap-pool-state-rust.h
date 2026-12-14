/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_ZSWAP_POOL_STATE_RUST_H
#define _LINUX_ZSWAP_POOL_STATE_RUST_H

#include <linux/crypto.h>
#include <linux/list.h>
#include <linux/percpu-refcount.h>
#include <linux/types.h>
#include <linux/workqueue.h>
#include <linux/zsmalloc.h>

struct crypto_acomp_ctx;

struct zswap_pool {
	struct zs_pool *zs_pool;
	struct crypto_acomp_ctx __percpu *acomp_ctx;
	struct percpu_ref ref;
	struct list_head list;
	struct work_struct release_work;
	struct hlist_node node;
	char tfm_name[CRYPTO_MAX_ALG_NAME];
};

enum rust_zswap_pool_backend_result {
	RUST_ZSWAP_POOL_BACKEND_OK,
	RUST_ZSWAP_POOL_BACKEND_ZS_POOL,
	RUST_ZSWAP_POOL_BACKEND_PERCPU,
	RUST_ZSWAP_POOL_BACKEND_CPUHP,
};

#ifdef CONFIG_RUST_ZSWAP_POOL_STATE

struct zswap_pool *zswap_pool_create(char *compressor);
void zswap_pool_destroy(struct zswap_pool *pool);
void __zswap_pool_empty(struct percpu_ref *ref);
void __zswap_pool_release(struct work_struct *work);
int __must_check zswap_pool_tryget(struct zswap_pool *pool);
void zswap_pool_get(struct zswap_pool *pool);
void zswap_pool_put(struct zswap_pool *pool);
struct zswap_pool *zswap_pool_current(void);
struct zswap_pool *zswap_pool_current_get(void);
struct zswap_pool *zswap_pool_find_get(char *compressor);

struct zswap_pool *rust_helper_zswap_pool_alloc(void);
void rust_helper_zswap_pool_free(struct zswap_pool *pool);
bool rust_helper_zswap_pool_has_pool(void);
bool rust_helper_zswap_pool_compressor_is_empty(const char *compressor);
enum rust_zswap_pool_backend_result
rust_helper_zswap_pool_prepare_backend(struct zswap_pool *pool,
				       const char *compressor);
void rust_helper_zswap_pool_remove_cpuhp(struct zswap_pool *pool);
void rust_helper_zswap_pool_destroy_backend(struct zswap_pool *pool);
int rust_helper_zswap_pool_ref_init(struct zswap_pool *pool);
void rust_helper_zswap_pool_ref_exit(struct zswap_pool *pool);
int rust_helper_zswap_pool_ref_tryget(struct zswap_pool *pool);
void rust_helper_zswap_pool_ref_get(struct zswap_pool *pool);
void rust_helper_zswap_pool_ref_put(struct zswap_pool *pool);
void rust_helper_zswap_pool_init_list(struct zswap_pool *pool);
void rust_helper_zswap_pool_list_del_rcu(struct zswap_pool *pool);
struct zswap_pool *rust_helper_zswap_pool_first_rcu(void);
struct zswap_pool *rust_helper_zswap_pool_next_rcu(struct zswap_pool *pool);
void rust_helper_zswap_pool_assert_lock(void);
void rust_helper_zswap_pool_lock(void);
void rust_helper_zswap_pool_unlock(void);
void rust_helper_zswap_pool_init_release_work(struct zswap_pool *pool);
void rust_helper_zswap_pool_schedule_release(struct zswap_pool *pool);
struct zswap_pool *rust_helper_zswap_pool_from_ref(struct percpu_ref *ref);
struct zswap_pool *rust_helper_zswap_pool_from_work(struct work_struct *work);
bool rust_helper_zswap_pool_name_eq(const struct zswap_pool *pool,
				    const char *compressor);
void rust_helper_zswap_pool_warn_no_pool(void);
void rust_helper_zswap_pool_warn_current(const struct zswap_pool *pool);
void rust_helper_zswap_pool_warn_nonzero(struct zswap_pool *pool);
void rust_helper_zswap_pool_debug_created(const struct zswap_pool *pool);
void rust_helper_zswap_pool_debug_destroying(const struct zswap_pool *pool);
void rust_helper_zswap_pool_enable_ever(void);

#endif /* CONFIG_RUST_ZSWAP_POOL_STATE */

#ifdef CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST

#define RUST_ZSWAP_POOL_TEST_STAGE_CREATE 0
#define RUST_ZSWAP_POOL_TEST_STAGE_BACKEND 1
#define RUST_ZSWAP_POOL_TEST_STAGE_REF 2
#define RUST_ZSWAP_POOL_TEST_STAGE_COUNT 3

u32 rust_zswap_pool_test_count(u32 stage);
u32 rust_zswap_pool_test_failure_count(void);
void rust_zswap_pool_test_reset(void);
void rust_zswap_pool_test_fail_next(u32 stage);
bool rust_zswap_pool_test_stage(u32 stage);
void rust_zswap_pool_test_release_done(void);
struct zswap_pool *rust_zswap_pool_test_find_get(char *compressor);

#endif /* CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST */

#endif /* _LINUX_ZSWAP_POOL_STATE_RUST_H */
