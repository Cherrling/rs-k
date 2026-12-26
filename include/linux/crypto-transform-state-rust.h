/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_CRYPTO_TRANSFORM_STATE_RUST_H
#define _LINUX_CRYPTO_TRANSFORM_STATE_RUST_H

#include <crypto/algapi.h>
#include <linux/crypto.h>

#ifdef CONFIG_RUST_CRYPTO_TRANSFORM_STATE

void *rust_helper_crypto_error_ptr(int error);
bool rust_helper_crypto_is_error(const void *ptr);
int rust_helper_crypto_error_value(const void *ptr);
bool rust_helper_crypto_fatal_signal_pending(void);

void *rust_helper_crypto_alloc(size_t size);
void *rust_helper_crypto_alloc_node(size_t size, int node);
void rust_helper_crypto_free(void *mem);
void rust_helper_crypto_free_sensitive(void *mem);

unsigned int rust_helper_crypto_ctxsize(struct crypto_alg *alg, u32 type,
					u32 mask);
void rust_helper_crypto_exit_ops(struct crypto_tfm *tfm);
struct crypto_alg *rust_helper_crypto_spawn_alg(struct crypto_spawn *spawn);

#endif /* CONFIG_RUST_CRYPTO_TRANSFORM_STATE */

#ifdef CONFIG_CRYPTO_TRANSFORM_STATE_KUNIT_TEST

#define RUST_CRYPTO_TRANSFORM_STATE_TEST_ALLOC_BASE_FAIL 0
#define RUST_CRYPTO_TRANSFORM_STATE_TEST_FRONTEND_ALLOC_FAIL 1
#define RUST_CRYPTO_TRANSFORM_STATE_TEST_FRONTEND_INIT_FAIL 2
#define RUST_CRYPTO_TRANSFORM_STATE_TEST_ALGORITHM_INIT_FAIL 3

void rust_crypto_transform_state_test_reset(void);
unsigned int rust_crypto_transform_state_test_count(unsigned int stage);
unsigned int rust_crypto_transform_state_test_failure_count(void);
void rust_crypto_transform_state_test_fail_next(unsigned int stage);

#endif /* CONFIG_CRYPTO_TRANSFORM_STATE_KUNIT_TEST */

#endif /* _LINUX_CRYPTO_TRANSFORM_STATE_RUST_H */
