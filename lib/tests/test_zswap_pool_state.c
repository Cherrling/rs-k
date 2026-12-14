// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/errno.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/string.h>
#include <linux/zswap.h>
#include <linux/zswap-pool-state-rust.h>

#define ZSWAP_POOL_TEST_WORKERS 4
#define ZSWAP_POOL_TEST_ITERATIONS 32
#define ZSWAP_POOL_TEST_TIMEOUT (5 * HZ)

static atomic_t release_count = ATOMIC_INIT(0);
static DECLARE_COMPLETION(release_complete);
static atomic_t workers_done;
static atomic_t worker_errors;
static struct completion workers_complete;

void rust_zswap_pool_test_release_done(void)
{
	atomic_inc(&release_count);
	complete_all(&release_complete);
}

static void zswap_pool_arm_release(void)
{
	atomic_set(&release_count, 0);
	reinit_completion(&release_complete);
}

static void zswap_pool_wait_release(struct kunit *test)
{
	KUNIT_ASSERT_GT(test,
			wait_for_completion_timeout(&release_complete,
						    ZSWAP_POOL_TEST_TIMEOUT),
			0);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&release_count));
}

static void zswap_pool_expect_count(struct kunit *test, u32 stage, u32 count)
{
	KUNIT_EXPECT_EQ(test, count, rust_zswap_pool_test_count(stage));
}

static struct zswap_pool *zswap_pool_create_default(struct kunit *test)
{
	struct zswap_pool *pool;

	pool = zswap_pool_create(CONFIG_ZSWAP_COMPRESSOR_DEFAULT);
	KUNIT_ASSERT_NOT_NULL(test, pool);
	KUNIT_EXPECT_STREQ(test, CONFIG_ZSWAP_COMPRESSOR_DEFAULT,
			   pool->tfm_name);
	KUNIT_EXPECT_FALSE(test, percpu_ref_is_zero(&pool->ref));
	return pool;
}

static void zswap_pool_test_failure_noop(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 0, zswap_pool_tryget(NULL));
	KUNIT_EXPECT_NULL(test, zswap_pool_create(NULL));
	KUNIT_EXPECT_NULL(test, zswap_pool_find_get(NULL));
	zswap_pool_get(NULL);
	zswap_pool_put(NULL);
}

static void zswap_pool_test_create_release(struct kunit *test)
{
	struct zswap_pool *pool;

	rust_zswap_pool_test_reset();
	pool = zswap_pool_create_default(test);
	zswap_pool_arm_release();
	percpu_ref_kill(&pool->ref);
	zswap_pool_wait_release(test);

	zswap_pool_expect_count(test, RUST_ZSWAP_POOL_TEST_STAGE_CREATE, 1);
	zswap_pool_expect_count(test, RUST_ZSWAP_POOL_TEST_STAGE_BACKEND, 1);
	zswap_pool_expect_count(test, RUST_ZSWAP_POOL_TEST_STAGE_REF, 1);
}

static void zswap_pool_test_reference_hold(struct kunit *test)
{
	struct zswap_pool *pool;

	pool = zswap_pool_create_default(test);
	zswap_pool_get(pool);
	KUNIT_EXPECT_TRUE(test, zswap_pool_tryget(pool));
	zswap_pool_arm_release();
	percpu_ref_kill(&pool->ref);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&release_count));
	zswap_pool_put(pool);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&release_count));
	zswap_pool_put(pool);
	zswap_pool_wait_release(test);
}

static void zswap_pool_test_failure_injection(struct kunit *test)
{
	struct zswap_pool *pool;

	rust_zswap_pool_test_reset();

	rust_zswap_pool_test_fail_next(RUST_ZSWAP_POOL_TEST_STAGE_CREATE);
	KUNIT_EXPECT_NULL(test,
			  zswap_pool_create(CONFIG_ZSWAP_COMPRESSOR_DEFAULT));

	rust_zswap_pool_test_fail_next(RUST_ZSWAP_POOL_TEST_STAGE_BACKEND);
	KUNIT_EXPECT_NULL(test,
			  zswap_pool_create(CONFIG_ZSWAP_COMPRESSOR_DEFAULT));

	rust_zswap_pool_test_fail_next(RUST_ZSWAP_POOL_TEST_STAGE_REF);
	KUNIT_EXPECT_NULL(test,
			  zswap_pool_create(CONFIG_ZSWAP_COMPRESSOR_DEFAULT));
	KUNIT_EXPECT_EQ(test, 3, rust_zswap_pool_test_failure_count());
	zswap_pool_expect_count(test, RUST_ZSWAP_POOL_TEST_STAGE_CREATE, 3);
	zswap_pool_expect_count(test, RUST_ZSWAP_POOL_TEST_STAGE_BACKEND, 2);
	zswap_pool_expect_count(test, RUST_ZSWAP_POOL_TEST_STAGE_REF, 1);

	pool = zswap_pool_create_default(test);
	zswap_pool_arm_release();
	percpu_ref_kill(&pool->ref);
	zswap_pool_wait_release(test);
}

static void zswap_pool_test_current_and_find(struct kunit *test)
{
	struct zswap_pool *current_pool;
	struct zswap_pool *found;

	KUNIT_ASSERT_TRUE(test, zswap_is_enabled());
	current_pool = zswap_pool_current_get();
	KUNIT_ASSERT_NOT_NULL(test, current_pool);
	KUNIT_EXPECT_STREQ(test, CONFIG_ZSWAP_COMPRESSOR_DEFAULT,
			   current_pool->tfm_name);

	found = rust_zswap_pool_test_find_get(current_pool->tfm_name);
	KUNIT_ASSERT_NOT_NULL(test, found);
	KUNIT_EXPECT_PTR_EQ(test, current_pool, found);
	zswap_pool_put(found);
	zswap_pool_put(current_pool);

	found = rust_zswap_pool_test_find_get("zswap-no-such-compressor");
	KUNIT_EXPECT_NULL(test, found);
}

static void zswap_pool_test_stage_controls(struct kunit *test)
{
	u32 stage;

	rust_zswap_pool_test_reset();
	for (stage = 0; stage < RUST_ZSWAP_POOL_TEST_STAGE_COUNT; stage++) {
		KUNIT_EXPECT_FALSE(test, rust_zswap_pool_test_stage(stage));
		KUNIT_EXPECT_EQ(test, 1, rust_zswap_pool_test_count(stage));
	}

	KUNIT_EXPECT_EQ(test, 0, rust_zswap_pool_test_count(U32_MAX));
	KUNIT_EXPECT_FALSE(test, rust_zswap_pool_test_stage(U32_MAX));
	KUNIT_EXPECT_FALSE(test, rust_zswap_pool_test_stage(stage));

	stage = RUST_ZSWAP_POOL_TEST_STAGE_REF;
	rust_zswap_pool_test_fail_next(stage);
	KUNIT_EXPECT_TRUE(test, rust_zswap_pool_test_stage(stage));
	KUNIT_EXPECT_FALSE(test, rust_zswap_pool_test_stage(stage));
	KUNIT_EXPECT_EQ(test, 1, rust_zswap_pool_test_failure_count());
}

static int zswap_pool_worker(void *data)
{
	const char *name = data;
	struct zswap_pool *pool;
	int iteration;

	for (iteration = 0; iteration < ZSWAP_POOL_TEST_ITERATIONS;
	     iteration++) {
		pool = zswap_pool_current_get();
		if (!pool || strcmp(pool->tfm_name, name)) {
			if (pool)
				zswap_pool_put(pool);
			atomic_inc(&worker_errors);
			break;
		}
		zswap_pool_put(pool);
	}

	atomic_inc(&workers_done);
	complete(&workers_complete);
	return 0;
}

static void zswap_pool_test_concurrent_acquire(struct kunit *test)
{
	struct zswap_pool *pool;
	struct task_struct *tasks[ZSWAP_POOL_TEST_WORKERS];
	int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	pool = zswap_pool_current_get();
	KUNIT_ASSERT_NOT_NULL(test, pool);

	atomic_set(&workers_done, 0);
	atomic_set(&worker_errors, 0);
	init_completion(&workers_complete);
	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		tasks[index] = kthread_run(zswap_pool_worker, pool->tfm_name,
					   "zswap-pool-%d", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}
	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		wait_for_completion(&workers_complete);

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(tasks), atomic_read(&workers_done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&worker_errors));
	zswap_pool_put(pool);
}

static struct kunit_case zswap_pool_state_test_cases[] = {
	KUNIT_CASE(zswap_pool_test_failure_noop),
	KUNIT_CASE(zswap_pool_test_create_release),
	KUNIT_CASE(zswap_pool_test_reference_hold),
	KUNIT_CASE(zswap_pool_test_failure_injection),
	KUNIT_CASE(zswap_pool_test_current_and_find),
	KUNIT_CASE(zswap_pool_test_stage_controls),
	KUNIT_CASE(zswap_pool_test_concurrent_acquire),
	{}
};

static struct kunit_suite zswap_pool_state_test_suite = {
	.name = "zswap-pool-state",
	.test_cases = zswap_pool_state_test_cases,
};

kunit_test_suite(zswap_pool_state_test_suite);
