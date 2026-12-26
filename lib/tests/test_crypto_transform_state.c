// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/crypto-transform-state-rust.h>
#include <linux/err.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/string.h>

#include "../../crypto/internal.h"

#define CRYPTO_TRANSFORM_TEST_WORKERS 4
#define CRYPTO_TRANSFORM_TEST_ROUNDS 64
#define CRYPTO_TRANSFORM_TEST_TIMEOUT (20 * HZ)

static const char crypto_transform_test_name[] =
	"crypto-transform-state-test-internal";

enum crypto_transform_test_trace_bit {
	CRYPTO_TRANSFORM_TEST_TRACE_ALG_INIT = BIT(0),
	CRYPTO_TRANSFORM_TEST_TRACE_ALG_EXIT = BIT(1),
	CRYPTO_TRANSFORM_TEST_TRACE_FRONTEND_INIT = BIT(2),
	CRYPTO_TRANSFORM_TEST_TRACE_FRONTEND_EXIT = BIT(3),
};

static struct crypto_alg crypto_transform_test_alg;
static struct crypto_type crypto_transform_test_frontend;
static bool crypto_transform_test_registered;
static atomic_t crypto_transform_test_trace;
static atomic_t crypto_transform_test_alg_init_calls;
static atomic_t crypto_transform_test_alg_exit_calls;
static atomic_t crypto_transform_test_frontend_init_calls;
static atomic_t crypto_transform_test_frontend_exit_calls;
static atomic_t crypto_transform_test_alg_init_result;
static atomic_t crypto_transform_test_alg_init_sets_exit;
static atomic_t crypto_transform_test_frontend_init_result;
static atomic_t crypto_transform_test_frontend_sets_exit;

static void crypto_transform_test_frontend_exit_callback(struct crypto_tfm *tfm)
{
	atomic_inc(&crypto_transform_test_frontend_exit_calls);
	atomic_or(CRYPTO_TRANSFORM_TEST_TRACE_FRONTEND_EXIT,
		  &crypto_transform_test_trace);
}

static int crypto_transform_test_alg_init_callback(struct crypto_tfm *tfm)
{
	atomic_inc(&crypto_transform_test_alg_init_calls);
	atomic_or(CRYPTO_TRANSFORM_TEST_TRACE_ALG_INIT,
		  &crypto_transform_test_trace);
	if (atomic_read(&crypto_transform_test_alg_init_sets_exit))
		WRITE_ONCE(tfm->exit,
			   crypto_transform_test_frontend_exit_callback);
	return atomic_read(&crypto_transform_test_alg_init_result);
}

static void crypto_transform_test_alg_exit_callback(struct crypto_tfm *tfm)
{
	atomic_inc(&crypto_transform_test_alg_exit_calls);
	atomic_or(CRYPTO_TRANSFORM_TEST_TRACE_ALG_EXIT,
		  &crypto_transform_test_trace);
}

static unsigned int
crypto_transform_test_frontend_ctxsize(struct crypto_alg *alg, u32 type,
				       u32 mask)
{
	return alg->cra_ctxsize;
}

static unsigned int
crypto_transform_test_frontend_extsize(struct crypto_alg *alg)
{
	return 16;
}

static int crypto_transform_test_frontend_init_callback(struct crypto_tfm *tfm)
{
	atomic_inc(&crypto_transform_test_frontend_init_calls);
	atomic_or(CRYPTO_TRANSFORM_TEST_TRACE_FRONTEND_INIT,
		  &crypto_transform_test_trace);
	if (atomic_read(&crypto_transform_test_frontend_sets_exit))
		WRITE_ONCE(tfm->exit,
			   crypto_transform_test_frontend_exit_callback);
	return atomic_read(&crypto_transform_test_frontend_init_result);
}

static void crypto_transform_test_reset(void)
{
	atomic_set(&crypto_transform_test_trace, 0);
	atomic_set(&crypto_transform_test_alg_init_calls, 0);
	atomic_set(&crypto_transform_test_alg_exit_calls, 0);
	atomic_set(&crypto_transform_test_frontend_init_calls, 0);
	atomic_set(&crypto_transform_test_frontend_exit_calls, 0);
	atomic_set(&crypto_transform_test_alg_init_result, 0);
	atomic_set(&crypto_transform_test_alg_init_sets_exit, 0);
	atomic_set(&crypto_transform_test_frontend_init_result, 0);
	atomic_set(&crypto_transform_test_frontend_sets_exit, 0);
}

static void crypto_transform_test_initialize_alg(struct crypto_alg *alg,
						 const char *name)
{
	memset(alg, 0, sizeof(*alg));
	INIT_LIST_HEAD(&alg->cra_list);
	INIT_LIST_HEAD(&alg->cra_users);
	refcount_set(&alg->cra_refcnt, 1);
	alg->cra_flags = CRYPTO_ALG_TYPE_CIPHER | CRYPTO_ALG_INTERNAL;
	alg->cra_blocksize = 16;
	alg->cra_ctxsize = 16;
	alg->cra_priority = 0;
	strscpy(alg->cra_name, name);
	strscpy(alg->cra_driver_name, name);
	alg->cra_type = &crypto_transform_test_frontend;
	alg->cra_init = crypto_transform_test_alg_init_callback;
	alg->cra_exit = crypto_transform_test_alg_exit_callback;
}

static void crypto_transform_test_initialize_frontend(void)
{
	memset(&crypto_transform_test_frontend, 0,
	       sizeof(crypto_transform_test_frontend));
	crypto_transform_test_frontend.ctxsize =
		crypto_transform_test_frontend_ctxsize;
	crypto_transform_test_frontend.extsize =
		crypto_transform_test_frontend_extsize;
	crypto_transform_test_frontend.init_tfm =
		crypto_transform_test_frontend_init_callback;
	crypto_transform_test_frontend.tfmsize = 32;
	crypto_transform_test_frontend.type = CRYPTO_ALG_TYPE_CIPHER;
	crypto_transform_test_frontend.maskclear = ~CRYPTO_ALG_TYPE_MASK;
	crypto_transform_test_frontend.maskset = CRYPTO_ALG_TYPE_CIPHER;
}

static void crypto_transform_test_initialize_spawn(struct crypto_spawn *spawn,
						   struct crypto_alg *alg)
{
	memset(spawn, 0, sizeof(*spawn));
	spawn->alg = alg;
	spawn->frontend = &crypto_transform_test_frontend;
}

static struct crypto_tfm *crypto_transform_test_frontend_tfm(void *mem)
{
	return mem + crypto_transform_test_frontend.tfmsize;
}

static void crypto_transform_test_case_base_lifecycle(struct kunit *test)
{
	struct crypto_tfm *tfm;

	crypto_transform_test_reset();
	tfm = crypto_alloc_base(crypto_transform_test_name,
				CRYPTO_ALG_TYPE_CIPHER | CRYPTO_ALG_INTERNAL,
				CRYPTO_ALG_TYPE_MASK | CRYPTO_ALG_INTERNAL);
	KUNIT_ASSERT_FALSE(test, IS_ERR(tfm));
	KUNIT_EXPECT_PTR_EQ(test, &crypto_transform_test_alg, tfm->__crt_alg);
	KUNIT_EXPECT_EQ(test, 0, tfm->node);
	KUNIT_EXPECT_EQ(test, 0U, tfm->crt_flags);
	KUNIT_EXPECT_PTR_EQ(test, NULL, tfm->fb);
	KUNIT_EXPECT_PTR_EQ(test, NULL, tfm->exit);
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&crypto_transform_test_alg_init_calls));
	KUNIT_EXPECT_EQ(test, CRYPTO_TRANSFORM_TEST_TRACE_ALG_INIT,
			atomic_read(&crypto_transform_test_trace));

	crypto_destroy_tfm(tfm, tfm);
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&crypto_transform_test_alg_exit_calls));
	KUNIT_EXPECT_EQ(
		test, 0,
		atomic_read(&crypto_transform_test_frontend_exit_calls));
	KUNIT_EXPECT_EQ(test,
			CRYPTO_TRANSFORM_TEST_TRACE_ALG_INIT |
				CRYPTO_TRANSFORM_TEST_TRACE_ALG_EXIT,
			atomic_read(&crypto_transform_test_trace));
	KUNIT_EXPECT_EQ(test, 1U,
			refcount_read(&crypto_transform_test_alg.cra_refcnt));
}

static void crypto_transform_test_case_frontend_lifecycle(struct kunit *test)
{
	struct crypto_tfm *tfm;
	void *mem;
	int ret;

	crypto_transform_test_reset();
	atomic_set(&crypto_transform_test_frontend_sets_exit, 1);
	ret = crypto_mod_get(&crypto_transform_test_alg) ? 1 : 0;
	KUNIT_ASSERT_EQ(test, 1, ret);
	mem = crypto_create_tfm_node(&crypto_transform_test_alg,
				     &crypto_transform_test_frontend, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(mem));
	tfm = crypto_transform_test_frontend_tfm(mem);
	KUNIT_EXPECT_PTR_EQ(test, &crypto_transform_test_alg, tfm->__crt_alg);
	KUNIT_EXPECT_EQ(test, 0, tfm->node);
	KUNIT_EXPECT_PTR_EQ(test, tfm, tfm->fb);
	KUNIT_EXPECT_PTR_EQ(
		test, (void *)crypto_transform_test_frontend_exit_callback,
		(void *)tfm->exit);
	KUNIT_EXPECT_EQ(test, 0,
			atomic_read(&crypto_transform_test_alg_init_calls));
	KUNIT_EXPECT_EQ(
		test, 1,
		atomic_read(&crypto_transform_test_frontend_init_calls));

	crypto_destroy_tfm(mem, tfm);
	KUNIT_EXPECT_EQ(test, 0,
			atomic_read(&crypto_transform_test_alg_exit_calls));
	KUNIT_EXPECT_EQ(
		test, 1,
		atomic_read(&crypto_transform_test_frontend_exit_calls));
	KUNIT_EXPECT_EQ(test, 1U,
			refcount_read(&crypto_transform_test_alg.cra_refcnt));

	crypto_transform_test_reset();
	atomic_set(&crypto_transform_test_frontend_sets_exit, 1);
	mem = crypto_alloc_tfm_node(
		crypto_transform_test_name, &crypto_transform_test_frontend,
		CRYPTO_ALG_TYPE_CIPHER | CRYPTO_ALG_INTERNAL,
		CRYPTO_ALG_TYPE_MASK | CRYPTO_ALG_INTERNAL, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(mem));
	tfm = crypto_transform_test_frontend_tfm(mem);
	KUNIT_EXPECT_PTR_EQ(test, tfm, tfm->fb);
	KUNIT_EXPECT_PTR_EQ(
		test, (void *)crypto_transform_test_frontend_exit_callback,
		(void *)tfm->exit);
	crypto_destroy_tfm(mem, tfm);
	KUNIT_EXPECT_EQ(
		test, 1,
		atomic_read(&crypto_transform_test_frontend_init_calls));
	KUNIT_EXPECT_EQ(
		test, 1,
		atomic_read(&crypto_transform_test_frontend_exit_calls));
	KUNIT_EXPECT_EQ(test, 1U,
			refcount_read(&crypto_transform_test_alg.cra_refcnt));
}

static void crypto_transform_test_case_spawn_lifecycle(struct kunit *test)
{
	struct crypto_spawn spawn;
	struct crypto_tfm *tfm;
	void *mem;

	crypto_transform_test_reset();
	atomic_set(&crypto_transform_test_frontend_sets_exit, 1);
	crypto_transform_test_initialize_spawn(&spawn,
					       &crypto_transform_test_alg);
	tfm = crypto_spawn_tfm(&spawn,
			       CRYPTO_ALG_TYPE_CIPHER | CRYPTO_ALG_INTERNAL,
			       CRYPTO_ALG_TYPE_MASK | CRYPTO_ALG_INTERNAL);
	KUNIT_ASSERT_FALSE(test, IS_ERR(tfm));
	KUNIT_EXPECT_PTR_EQ(test, &crypto_transform_test_alg, tfm->__crt_alg);
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&crypto_transform_test_alg_init_calls));
	crypto_destroy_tfm(tfm, tfm);
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&crypto_transform_test_alg_exit_calls));
	KUNIT_EXPECT_EQ(test, 1U,
			refcount_read(&crypto_transform_test_alg.cra_refcnt));

	crypto_transform_test_reset();
	atomic_set(&crypto_transform_test_frontend_sets_exit, 1);
	mem = crypto_spawn_tfm2(&spawn);
	KUNIT_ASSERT_FALSE(test, IS_ERR(mem));
	tfm = crypto_transform_test_frontend_tfm(mem);
	KUNIT_EXPECT_PTR_EQ(test, &crypto_transform_test_alg, tfm->__crt_alg);
	KUNIT_EXPECT_PTR_EQ(
		test, (void *)crypto_transform_test_frontend_exit_callback,
		(void *)tfm->exit);
	crypto_destroy_tfm(mem, tfm);
	KUNIT_EXPECT_EQ(
		test, 1,
		atomic_read(&crypto_transform_test_frontend_init_calls));
	KUNIT_EXPECT_EQ(
		test, 1,
		atomic_read(&crypto_transform_test_frontend_exit_calls));
	KUNIT_EXPECT_EQ(test, 1U,
			refcount_read(&crypto_transform_test_alg.cra_refcnt));

	tfm = crypto_spawn_tfm(&spawn, 0, CRYPTO_ALG_TYPE_MASK);
	KUNIT_ASSERT_TRUE(test, IS_ERR(tfm));
	KUNIT_EXPECT_EQ(test, -EINVAL, PTR_ERR(tfm));
	KUNIT_EXPECT_EQ(test, 1U,
			refcount_read(&crypto_transform_test_alg.cra_refcnt));

	spawn.dead = true;
	tfm = crypto_spawn_tfm(&spawn,
			       CRYPTO_ALG_TYPE_CIPHER | CRYPTO_ALG_INTERNAL,
			       CRYPTO_ALG_TYPE_MASK | CRYPTO_ALG_INTERNAL);
	KUNIT_ASSERT_TRUE(test, IS_ERR(tfm));
	KUNIT_EXPECT_EQ(test, -EAGAIN, PTR_ERR(tfm));
	mem = crypto_spawn_tfm2(&spawn);
	KUNIT_ASSERT_TRUE(test, IS_ERR(mem));
	KUNIT_EXPECT_EQ(test, -EAGAIN, PTR_ERR(mem));
	KUNIT_EXPECT_EQ(test, 1U,
			refcount_read(&crypto_transform_test_alg.cra_refcnt));
}

static void
crypto_transform_test_case_exit_order_and_recovery(struct kunit *test)
{
	struct crypto_alg local_alg;
	struct crypto_tfm *tfm;
	void *mem;

	crypto_transform_test_reset();
	atomic_set(&crypto_transform_test_alg_init_sets_exit, 1);
	atomic_set(&crypto_transform_test_alg_init_result, -EIO);
	tfm = __crypto_alloc_tfm(&crypto_transform_test_alg,
				 CRYPTO_ALG_TYPE_CIPHER | CRYPTO_ALG_INTERNAL,
				 CRYPTO_ALG_TYPE_MASK | CRYPTO_ALG_INTERNAL);
	KUNIT_ASSERT_TRUE(test, IS_ERR(tfm));
	KUNIT_EXPECT_EQ(test, -EIO, PTR_ERR(tfm));
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&crypto_transform_test_alg_init_calls));
	KUNIT_EXPECT_EQ(test, 0,
			atomic_read(&crypto_transform_test_alg_exit_calls));
	KUNIT_EXPECT_EQ(
		test, 1,
		atomic_read(&crypto_transform_test_frontend_exit_calls));
	KUNIT_EXPECT_EQ(test,
			CRYPTO_TRANSFORM_TEST_TRACE_ALG_INIT |
				CRYPTO_TRANSFORM_TEST_TRACE_FRONTEND_EXIT,
			atomic_read(&crypto_transform_test_trace));
	KUNIT_EXPECT_EQ(test, 1U,
			refcount_read(&crypto_transform_test_alg.cra_refcnt));

	crypto_transform_test_reset();
	atomic_set(&crypto_transform_test_frontend_sets_exit, 0);
	tfm = crypto_alloc_base(crypto_transform_test_name,
				CRYPTO_ALG_TYPE_CIPHER | CRYPTO_ALG_INTERNAL,
				CRYPTO_ALG_TYPE_MASK | CRYPTO_ALG_INTERNAL);
	KUNIT_ASSERT_FALSE(test, IS_ERR(tfm));
	crypto_destroy_tfm(tfm, tfm);
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&crypto_transform_test_alg_init_calls));
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&crypto_transform_test_alg_exit_calls));

	crypto_transform_test_initialize_alg(
		&local_alg, "crypto-transform-state-local-eagain");
	crypto_transform_test_reset();
	atomic_set(&crypto_transform_test_frontend_sets_exit, 0);
	atomic_set(&crypto_transform_test_alg_init_sets_exit, 1);
	atomic_set(&crypto_transform_test_alg_init_result, -EAGAIN);
	mem = crypto_create_tfm_node(
		&local_alg, &crypto_transform_test_frontend, NUMA_NO_NODE);
	KUNIT_ASSERT_TRUE(test, IS_ERR(mem));
	KUNIT_EXPECT_EQ(test, -EAGAIN, PTR_ERR(mem));
	KUNIT_EXPECT_TRUE(test, local_alg.cra_flags & CRYPTO_ALG_DYING);
	KUNIT_EXPECT_EQ(
		test, 1,
		atomic_read(&crypto_transform_test_frontend_exit_calls));
	crypto_mod_put(&local_alg);

	crypto_transform_test_reset();
	crypto_destroy_tfm(NULL, NULL);
	crypto_destroy_tfm(ERR_PTR(-ENOMEM), ERR_PTR(-ENOMEM));
	KUNIT_EXPECT_EQ(test, 0,
			atomic_read(&crypto_transform_test_alg_exit_calls));
	KUNIT_EXPECT_EQ(
		test, 0,
		atomic_read(&crypto_transform_test_frontend_exit_calls));
}

struct crypto_transform_test_worker_set;

struct crypto_transform_test_worker {
	struct task_struct *task;
	struct completion complete;
	unsigned int index;
	struct crypto_transform_test_worker_set *set;
};

struct crypto_transform_test_worker_set {
	struct crypto_transform_test_worker
		workers[CRYPTO_TRANSFORM_TEST_WORKERS];
	atomic_t done;
	atomic_t errors;
};

static int crypto_transform_test_concurrent_worker(void *data)
{
	struct crypto_transform_test_worker *worker = data;
	struct crypto_transform_test_worker_set *set = worker->set;
	unsigned int round;

	for (round = 0; round < CRYPTO_TRANSFORM_TEST_ROUNDS; round++) {
		if ((round & 1) == 0) {
			struct crypto_tfm *tfm;

			tfm = crypto_alloc_base(
				crypto_transform_test_name,
				CRYPTO_ALG_TYPE_CIPHER | CRYPTO_ALG_INTERNAL,
				CRYPTO_ALG_TYPE_MASK | CRYPTO_ALG_INTERNAL);
			if (IS_ERR(tfm)) {
				atomic_inc(&set->errors);
				continue;
			}
			if (tfm->__crt_alg != &crypto_transform_test_alg)
				atomic_inc(&set->errors);
			crypto_destroy_tfm(tfm, tfm);
		} else {
			struct crypto_tfm *tfm;
			void *mem;

			mem = crypto_alloc_tfm_node(
				crypto_transform_test_name,
				&crypto_transform_test_frontend,
				CRYPTO_ALG_TYPE_CIPHER | CRYPTO_ALG_INTERNAL,
				CRYPTO_ALG_TYPE_MASK | CRYPTO_ALG_INTERNAL,
				NUMA_NO_NODE);
			if (IS_ERR(mem)) {
				atomic_inc(&set->errors);
				continue;
			}
			tfm = crypto_transform_test_frontend_tfm(mem);
			if (tfm->__crt_alg != &crypto_transform_test_alg ||
			    tfm->fb != tfm ||
			    tfm->exit !=
				    crypto_transform_test_frontend_exit_callback)
				atomic_inc(&set->errors);
			crypto_destroy_tfm(mem, tfm);
		}
	}

	atomic_inc(&set->done);
	complete(&worker->complete);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void crypto_transform_test_stop_workers(void *data)
{
	struct crypto_transform_test_worker_set *set = data;
	unsigned int index;

	for (index = 0; index < CRYPTO_TRANSFORM_TEST_WORKERS; index++) {
		if (!set->workers[index].task ||
		    IS_ERR(set->workers[index].task))
			continue;
		kthread_stop(set->workers[index].task);
	}
}

static void crypto_transform_test_case_concurrent(struct kunit *test)
{
	struct crypto_transform_test_worker_set *set;
	unsigned long timeout;
	unsigned int index;
	int ret;

	if (num_online_cpus() < CRYPTO_TRANSFORM_TEST_WORKERS) {
		kunit_skip(test, "requires four online CPUs");
		return;
	}

	crypto_transform_test_reset();
	atomic_set(&crypto_transform_test_frontend_sets_exit, 1);
	set = kunit_kzalloc(test, sizeof(*set), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, set);
	for (index = 0; index < CRYPTO_TRANSFORM_TEST_WORKERS; index++) {
		init_completion(&set->workers[index].complete);
		set->workers[index].index = index;
		set->workers[index].set = set;
	}
	atomic_set(&set->done, 0);
	atomic_set(&set->errors, 0);

	ret = kunit_add_action_or_reset(
		test, crypto_transform_test_stop_workers, set);
	KUNIT_ASSERT_EQ(test, 0, ret);
	for (index = 0; index < CRYPTO_TRANSFORM_TEST_WORKERS; index++) {
		set->workers[index].task =
			kthread_run(crypto_transform_test_concurrent_worker,
				    &set->workers[index],
				    "crypto-transform-test-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(set->workers[index].task));
	}

	for (index = 0; index < CRYPTO_TRANSFORM_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(
			&set->workers[index].complete,
			CRYPTO_TRANSFORM_TEST_TIMEOUT);
		KUNIT_ASSERT_GT(test, timeout, 0);
	}

	KUNIT_EXPECT_EQ(test, CRYPTO_TRANSFORM_TEST_WORKERS,
			atomic_read(&set->done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&set->errors));
	KUNIT_EXPECT_EQ(test,
			CRYPTO_TRANSFORM_TEST_WORKERS *
				(CRYPTO_TRANSFORM_TEST_ROUNDS / 2),
			atomic_read(&crypto_transform_test_alg_init_calls));
	KUNIT_EXPECT_EQ(test,
			CRYPTO_TRANSFORM_TEST_WORKERS *
				(CRYPTO_TRANSFORM_TEST_ROUNDS / 2),
			atomic_read(&crypto_transform_test_alg_exit_calls));
	KUNIT_EXPECT_EQ(
		test,
		CRYPTO_TRANSFORM_TEST_WORKERS *
			(CRYPTO_TRANSFORM_TEST_ROUNDS / 2),
		atomic_read(&crypto_transform_test_frontend_init_calls));
	KUNIT_EXPECT_EQ(
		test,
		CRYPTO_TRANSFORM_TEST_WORKERS *
			(CRYPTO_TRANSFORM_TEST_ROUNDS / 2),
		atomic_read(&crypto_transform_test_frontend_exit_calls));
	KUNIT_EXPECT_EQ(test, 1U,
			refcount_read(&crypto_transform_test_alg.cra_refcnt));

	kunit_remove_action(test, crypto_transform_test_stop_workers, set);
	crypto_transform_test_stop_workers(set);
}

#ifdef CONFIG_RUST_CRYPTO_TRANSFORM_STATE

#define CRYPTO_TRANSFORM_TEST_STATE_BASE_ENTRY 17
#define CRYPTO_TRANSFORM_TEST_STATE_ALLOC_BASE_ENTRY 0
#define CRYPTO_TRANSFORM_TEST_STATE_ALLOC_NAMED_ENTRY 4
#define CRYPTO_TRANSFORM_TEST_STATE_CREATE_ENTRY 6
#define CRYPTO_TRANSFORM_TEST_STATE_DESTROY_ENTRY 11
#define CRYPTO_TRANSFORM_TEST_STATE_SPAWN_ENTRY 12
#define CRYPTO_TRANSFORM_TEST_STATE_SPAWN_FRONTEND_ENTRY 15

static void crypto_transform_test_case_direct_entries(struct kunit *test)
{
	struct crypto_spawn spawn;
	struct crypto_tfm *tfm;
	void *mem;

	crypto_transform_test_reset();
	atomic_set(&crypto_transform_test_frontend_sets_exit, 1);
	rust_crypto_transform_state_test_reset();
	crypto_transform_test_initialize_spawn(&spawn,
					       &crypto_transform_test_alg);

	tfm = crypto_alloc_base(crypto_transform_test_name,
				CRYPTO_ALG_TYPE_CIPHER | CRYPTO_ALG_INTERNAL,
				CRYPTO_ALG_TYPE_MASK | CRYPTO_ALG_INTERNAL);
	KUNIT_ASSERT_FALSE(test, IS_ERR(tfm));
	crypto_destroy_tfm(tfm, tfm);

	KUNIT_ASSERT_TRUE(test, crypto_mod_get(&crypto_transform_test_alg));
	mem = crypto_create_tfm_node(&crypto_transform_test_alg,
				     &crypto_transform_test_frontend,
				     NUMA_NO_NODE);
	KUNIT_ASSERT_FALSE(test, IS_ERR(mem));
	crypto_destroy_tfm(mem, crypto_transform_test_frontend_tfm(mem));

	mem = crypto_alloc_tfm_node(
		crypto_transform_test_name, &crypto_transform_test_frontend,
		CRYPTO_ALG_TYPE_CIPHER | CRYPTO_ALG_INTERNAL,
		CRYPTO_ALG_TYPE_MASK | CRYPTO_ALG_INTERNAL, NUMA_NO_NODE);
	KUNIT_ASSERT_FALSE(test, IS_ERR(mem));
	crypto_destroy_tfm(mem, crypto_transform_test_frontend_tfm(mem));

	tfm = crypto_spawn_tfm(&spawn,
			       CRYPTO_ALG_TYPE_CIPHER | CRYPTO_ALG_INTERNAL,
			       CRYPTO_ALG_TYPE_MASK | CRYPTO_ALG_INTERNAL);
	KUNIT_ASSERT_FALSE(test, IS_ERR(tfm));
	crypto_destroy_tfm(tfm, tfm);

	mem = crypto_spawn_tfm2(&spawn);
	KUNIT_ASSERT_FALSE(test, IS_ERR(mem));
	crypto_destroy_tfm(mem, crypto_transform_test_frontend_tfm(mem));

	KUNIT_ASSERT_TRUE(test, crypto_mod_get(&crypto_transform_test_alg));
	tfm = __crypto_alloc_tfm(&crypto_transform_test_alg,
				 CRYPTO_ALG_TYPE_CIPHER | CRYPTO_ALG_INTERNAL,
				 CRYPTO_ALG_TYPE_MASK | CRYPTO_ALG_INTERNAL);
	KUNIT_ASSERT_FALSE(test, IS_ERR(tfm));
	crypto_destroy_tfm(tfm, tfm);
	KUNIT_EXPECT_EQ(test, 1U,
			refcount_read(&crypto_transform_test_alg.cra_refcnt));

	KUNIT_EXPECT_GE(test,
			rust_crypto_transform_state_test_count(
				CRYPTO_TRANSFORM_TEST_STATE_BASE_ENTRY),
			1U);
	KUNIT_EXPECT_GE(test,
			rust_crypto_transform_state_test_count(
				CRYPTO_TRANSFORM_TEST_STATE_ALLOC_BASE_ENTRY),
			1U);
	KUNIT_EXPECT_GE(test,
			rust_crypto_transform_state_test_count(
				CRYPTO_TRANSFORM_TEST_STATE_ALLOC_NAMED_ENTRY),
			1U);
	KUNIT_EXPECT_GE(test,
			rust_crypto_transform_state_test_count(
				CRYPTO_TRANSFORM_TEST_STATE_CREATE_ENTRY),
			1U);
	KUNIT_EXPECT_GE(test,
			rust_crypto_transform_state_test_count(
				CRYPTO_TRANSFORM_TEST_STATE_DESTROY_ENTRY),
			1U);
	KUNIT_EXPECT_GE(test,
			rust_crypto_transform_state_test_count(
				CRYPTO_TRANSFORM_TEST_STATE_SPAWN_ENTRY),
			1U);
	KUNIT_EXPECT_GE(
		test,
		rust_crypto_transform_state_test_count(
			CRYPTO_TRANSFORM_TEST_STATE_SPAWN_FRONTEND_ENTRY),
		1U);
}

struct crypto_transform_test_failure_case {
	unsigned int failure_stage;
	unsigned int trace_stage;
	void (*run)(struct kunit *test);
};

static void crypto_transform_test_failure_recover(struct kunit *test)
{
	struct crypto_spawn spawn;
	struct crypto_tfm *tfm;
	void *mem;

	atomic_set(&crypto_transform_test_frontend_sets_exit, 1);
	atomic_set(&crypto_transform_test_frontend_init_result, 0);
	crypto_transform_test_initialize_spawn(&spawn,
					       &crypto_transform_test_alg);
	mem = crypto_spawn_tfm2(&spawn);
	KUNIT_ASSERT_FALSE(test, IS_ERR(mem));
	tfm = crypto_transform_test_frontend_tfm(mem);
	KUNIT_EXPECT_PTR_EQ(test, &crypto_transform_test_alg, tfm->__crt_alg);
	crypto_destroy_tfm(mem, tfm);
	KUNIT_EXPECT_EQ(test, 1U,
			refcount_read(&crypto_transform_test_alg.cra_refcnt));
}

static void crypto_transform_test_failure_alloc_base(struct kunit *test)
{
	struct crypto_spawn spawn;
	struct crypto_tfm *tfm;

	crypto_transform_test_initialize_spawn(&spawn,
					       &crypto_transform_test_alg);
	tfm = crypto_spawn_tfm(&spawn,
			       CRYPTO_ALG_TYPE_CIPHER | CRYPTO_ALG_INTERNAL,
			       CRYPTO_ALG_TYPE_MASK | CRYPTO_ALG_INTERNAL);
	if (!IS_ERR(tfm))
		crypto_destroy_tfm(tfm, tfm);
	KUNIT_EXPECT_TRUE(test, IS_ERR(tfm));
	if (IS_ERR(tfm))
		KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(tfm));
	KUNIT_EXPECT_EQ(test, 1U,
			refcount_read(&crypto_transform_test_alg.cra_refcnt));
	crypto_transform_test_failure_recover(test);
}

static void crypto_transform_test_failure_frontend_alloc(struct kunit *test)
{
	struct crypto_spawn spawn;
	void *mem;

	atomic_set(&crypto_transform_test_frontend_sets_exit, 1);
	crypto_transform_test_initialize_spawn(&spawn,
					       &crypto_transform_test_alg);
	mem = crypto_spawn_tfm2(&spawn);
	if (!IS_ERR(mem)) {
		crypto_destroy_tfm(mem,
				   crypto_transform_test_frontend_tfm(mem));
	} else {
		KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(mem));
	}
	KUNIT_EXPECT_TRUE(test, IS_ERR(mem));
	KUNIT_EXPECT_EQ(test, 1U,
			refcount_read(&crypto_transform_test_alg.cra_refcnt));
	crypto_transform_test_failure_recover(test);
}

static void crypto_transform_test_failure_frontend_init(struct kunit *test)
{
	struct crypto_spawn spawn;
	void *mem;

	atomic_set(&crypto_transform_test_frontend_sets_exit, 1);
	crypto_transform_test_initialize_spawn(&spawn,
					       &crypto_transform_test_alg);
	mem = crypto_spawn_tfm2(&spawn);
	if (!IS_ERR(mem)) {
		crypto_destroy_tfm(mem,
				   crypto_transform_test_frontend_tfm(mem));
	} else {
		KUNIT_EXPECT_EQ(test, -EIO, PTR_ERR(mem));
	}
	KUNIT_EXPECT_TRUE(test, IS_ERR(mem));
	KUNIT_EXPECT_EQ(test, 1U,
			refcount_read(&crypto_transform_test_alg.cra_refcnt));
	crypto_transform_test_failure_recover(test);
}

static void crypto_transform_test_failure_algorithm_init(struct kunit *test)
{
	struct crypto_spawn spawn;
	void *mem;

	atomic_set(&crypto_transform_test_frontend_sets_exit, 0);
	crypto_transform_test_initialize_spawn(&spawn,
					       &crypto_transform_test_alg);
	mem = crypto_spawn_tfm2(&spawn);
	if (!IS_ERR(mem)) {
		crypto_destroy_tfm(mem,
				   crypto_transform_test_frontend_tfm(mem));
	} else {
		KUNIT_EXPECT_EQ(test, -EIO, PTR_ERR(mem));
	}
	KUNIT_EXPECT_TRUE(test, IS_ERR(mem));
	KUNIT_EXPECT_EQ(test, 1U,
			refcount_read(&crypto_transform_test_alg.cra_refcnt));
	crypto_transform_test_failure_recover(test);
}

static const struct crypto_transform_test_failure_case
	crypto_transform_test_failure_cases[] = {
		{
			.failure_stage =
				RUST_CRYPTO_TRANSFORM_STATE_TEST_ALLOC_BASE_FAIL,
			.trace_stage = 1,
			.run = crypto_transform_test_failure_alloc_base,
		},
		{
			.failure_stage =
				RUST_CRYPTO_TRANSFORM_STATE_TEST_FRONTEND_ALLOC_FAIL,
			.trace_stage = 7,
			.run = crypto_transform_test_failure_frontend_alloc,
		},
		{
			.failure_stage =
				RUST_CRYPTO_TRANSFORM_STATE_TEST_FRONTEND_INIT_FAIL,
			.trace_stage = 8,
			.run = crypto_transform_test_failure_frontend_init,
		},
		{
			.failure_stage =
				RUST_CRYPTO_TRANSFORM_STATE_TEST_ALGORITHM_INIT_FAIL,
			.trace_stage = 9,
			.run = crypto_transform_test_failure_algorithm_init,
		},
	};

static void crypto_transform_test_case_failure_rollback(struct kunit *test)
{
	const struct crypto_transform_test_failure_case *failure;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(crypto_transform_test_failure_cases);
	     index++) {
		failure = &crypto_transform_test_failure_cases[index];
		crypto_transform_test_reset();
		rust_crypto_transform_state_test_reset();
		rust_crypto_transform_state_test_fail_next(
			failure->failure_stage);
		failure->run(test);
		KUNIT_EXPECT_EQ(
			test, 1U,
			rust_crypto_transform_state_test_failure_count());
		KUNIT_EXPECT_GE(test,
				rust_crypto_transform_state_test_count(
					failure->trace_stage),
				1U);
	}
}

#endif /* CONFIG_RUST_CRYPTO_TRANSFORM_STATE */

static struct kunit_case crypto_transform_test_cases[] = {
	KUNIT_CASE(crypto_transform_test_case_base_lifecycle),
	KUNIT_CASE(crypto_transform_test_case_frontend_lifecycle),
	KUNIT_CASE(crypto_transform_test_case_spawn_lifecycle),
	KUNIT_CASE(crypto_transform_test_case_exit_order_and_recovery),
	KUNIT_CASE(crypto_transform_test_case_concurrent),
#ifdef CONFIG_RUST_CRYPTO_TRANSFORM_STATE
	KUNIT_CASE(crypto_transform_test_case_direct_entries),
	KUNIT_CASE(crypto_transform_test_case_failure_rollback),
#endif
	{}
};

static int crypto_transform_test_suite_init(struct kunit *test)
{
	int ret;

	crypto_transform_test_reset();
	crypto_transform_test_initialize_frontend();
	crypto_transform_test_initialize_alg(&crypto_transform_test_alg,
					     crypto_transform_test_name);
	ret = crypto_register_alg(&crypto_transform_test_alg);
	if (!ret)
		crypto_transform_test_registered = true;
	return ret;
}

static void crypto_transform_test_suite_exit(struct kunit *test)
{
	if (crypto_transform_test_registered)
		crypto_unregister_alg(&crypto_transform_test_alg);
	crypto_transform_test_registered = false;
}

static struct kunit_suite crypto_transform_test_suite = {
	.name = "crypto-transform-state",
	.test_cases = crypto_transform_test_cases,
	.init = crypto_transform_test_suite_init,
	.exit = crypto_transform_test_suite_exit,
};

kunit_test_suite(crypto_transform_test_suite);

MODULE_DESCRIPTION("KUnit tests for native crypto transform state");
MODULE_LICENSE("GPL");
