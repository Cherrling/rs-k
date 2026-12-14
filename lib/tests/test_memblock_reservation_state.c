// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/limits.h>
#include <linux/memblock-reservation-state-rust.h>

#define MEMBLOCK_TEST_REGION_COUNT 8

enum memblock_test_stage {
	MEMBLOCK_TEST_RESERVE,
	MEMBLOCK_TEST_PHYS_FREE,
	MEMBLOCK_TEST_FREE,
	MEMBLOCK_TEST_MARK_NOINIT,
	MEMBLOCK_TEST_MARK_KERN,
	MEMBLOCK_TEST_REMOVE_RANGE,
	MEMBLOCK_TEST_STAGE_COUNT,
};

struct memblock_test_ctx {
	struct memblock_type type;
	struct memblock_region regions[MEMBLOCK_TEST_REGION_COUNT];
};

static atomic_t worker_count = ATOMIC_INIT(0);
static struct completion workers_done;

static int memblock_reservation_state_test_init(struct kunit *test)
{
	struct memblock_test_ctx *ctx;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	if (!ctx)
		return -ENOMEM;

	ctx->type.max = ARRAY_SIZE(ctx->regions);
	ctx->type.regions = ctx->regions;
	ctx->type.name = "reserved-test";
	test->priv = ctx;
	return 0;
}

static void memblock_reservation_state_test_reserve(struct kunit *test)
{
	struct memblock_test_ctx *ctx = test->priv;
	int ret;

	ret = rust_memblock_test_reserve(&ctx->type, 0x1000, 0x3000, 1,
					 MEMBLOCK_RSRV_KERN);
	KUNIT_EXPECT_EQ(test, ret, 0);
	KUNIT_EXPECT_EQ(test, ctx->type.cnt, 1);
	KUNIT_EXPECT_EQ(test, ctx->type.total_size, 0x3000);
	KUNIT_EXPECT_EQ(test, ctx->regions[0].base, 0x1000);
	KUNIT_EXPECT_EQ(test, ctx->regions[0].size, 0x3000);
	KUNIT_EXPECT_EQ(test, ctx->regions[0].flags, MEMBLOCK_RSRV_KERN);
}

static void memblock_reservation_state_test_zero_size(struct kunit *test)
{
	struct memblock_test_ctx *ctx = test->priv;
	int ret;

	ret = rust_memblock_test_reserve(&ctx->type, 0x1000, 0, 0,
					 MEMBLOCK_NONE);
	KUNIT_EXPECT_EQ(test, ret, 0);
	KUNIT_EXPECT_EQ(test, ctx->type.cnt, 0);
	KUNIT_EXPECT_EQ(test, ctx->type.total_size, 0);
}

static void memblock_reservation_state_test_remove(struct kunit *test)
{
	struct memblock_test_ctx *ctx = test->priv;
	int ret;

	ret = rust_memblock_test_reserve(&ctx->type, 0x1000, 0x3000, 0,
					 MEMBLOCK_NONE);
	KUNIT_ASSERT_EQ(test, ret, 0);
	ret = rust_memblock_test_remove(&ctx->type, 0x1800, 0x1000);
	KUNIT_EXPECT_EQ(test, ret, 0);
	KUNIT_EXPECT_EQ(test, ctx->type.cnt, 2);
	KUNIT_EXPECT_EQ(test, ctx->type.total_size, 0x2000);
	KUNIT_EXPECT_EQ(test, ctx->regions[0].base, 0x1000);
	KUNIT_EXPECT_EQ(test, ctx->regions[0].size, 0x800);
	KUNIT_EXPECT_EQ(test, ctx->regions[1].base, 0x2800);
	KUNIT_EXPECT_EQ(test, ctx->regions[1].size, 0x1800);
}

static void memblock_reservation_state_test_mark_noinit(struct kunit *test)
{
	struct memblock_test_ctx *ctx = test->priv;
	int ret;

	ret = rust_memblock_test_reserve(&ctx->type, 0x10000, 0x4000, 0,
					 MEMBLOCK_NONE);
	KUNIT_ASSERT_EQ(test, ret, 0);
	ret = rust_memblock_test_mark(&ctx->type, 0x12000, 0x1000,
				      MEMBLOCK_RSRV_NOINIT);
	KUNIT_EXPECT_EQ(test, ret, 0);
	KUNIT_EXPECT_EQ(test, ctx->type.cnt, 3);
	KUNIT_EXPECT_EQ(test, ctx->type.total_size, 0x4000);
	KUNIT_EXPECT_EQ(test, ctx->regions[1].base, 0x12000);
	KUNIT_EXPECT_EQ(test, ctx->regions[1].size, 0x1000);
	KUNIT_EXPECT_EQ(test, ctx->regions[1].flags, MEMBLOCK_RSRV_NOINIT);
}

static void memblock_reservation_state_test_mark_kern(struct kunit *test)
{
	struct memblock_test_ctx *ctx = test->priv;
	int ret;

	ret = rust_memblock_test_reserve(&ctx->type, 0x20000, 0x4000, 0,
					 MEMBLOCK_NONE);
	KUNIT_ASSERT_EQ(test, ret, 0);
	ret = rust_memblock_test_mark(&ctx->type, 0x22000, 0x1000,
				      MEMBLOCK_RSRV_KERN);
	KUNIT_EXPECT_EQ(test, ret, 0);
	KUNIT_EXPECT_EQ(test, ctx->type.cnt, 3);
	KUNIT_EXPECT_EQ(test, ctx->type.total_size, 0x4000);
	KUNIT_EXPECT_EQ(test, ctx->regions[1].base, 0x22000);
	KUNIT_EXPECT_EQ(test, ctx->regions[1].size, 0x1000);
	KUNIT_EXPECT_EQ(test, ctx->regions[1].flags, MEMBLOCK_RSRV_KERN);
}

static void memblock_reservation_state_test_remove_policy(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test, rust_memblock_test_should_remove(false, false));
	KUNIT_EXPECT_TRUE(test, rust_memblock_test_should_remove(false, true));
	KUNIT_EXPECT_FALSE(test, rust_memblock_test_should_remove(true, false));
	KUNIT_EXPECT_TRUE(test, rust_memblock_test_should_remove(true, true));
}

static void memblock_reservation_state_test_release_policy(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test, rust_memblock_test_should_release(false));
	KUNIT_EXPECT_TRUE(test, rust_memblock_test_should_release(true));
}

static void memblock_reservation_state_test_production_empty(struct kunit *test)
{
	rust_memblock_test_reset();

	KUNIT_EXPECT_EQ(
		test, __memblock_reserve(0, 0, NUMA_NO_NODE, MEMBLOCK_NONE), 0);
	memblock_free(NULL, 0);
	KUNIT_EXPECT_EQ(test, memblock_phys_free(0, 0), 0);
	KUNIT_EXPECT_EQ(test, memblock_reserved_mark_noinit(0, 0), 0);
	KUNIT_EXPECT_EQ(test, memblock_reserved_mark_kern(0, 0), 0);

	KUNIT_EXPECT_EQ(test, rust_memblock_test_count(MEMBLOCK_TEST_RESERVE),
			1);
	KUNIT_EXPECT_EQ(test, rust_memblock_test_count(MEMBLOCK_TEST_FREE), 1);
	KUNIT_EXPECT_EQ(test, rust_memblock_test_count(MEMBLOCK_TEST_PHYS_FREE),
			1);
	KUNIT_EXPECT_EQ(test,
			rust_memblock_test_count(MEMBLOCK_TEST_MARK_NOINIT), 1);
	KUNIT_EXPECT_EQ(test, rust_memblock_test_count(MEMBLOCK_TEST_MARK_KERN),
			1);
}

static void
memblock_reservation_state_test_failure_injection(struct kunit *test)
{
	rust_memblock_test_reset();

	rust_memblock_test_fail_next(MEMBLOCK_TEST_RESERVE);
	KUNIT_EXPECT_EQ(test,
			__memblock_reserve(0, 0, NUMA_NO_NODE, MEMBLOCK_NONE),
			-ENOMEM);
	rust_memblock_test_fail_next(MEMBLOCK_TEST_FREE);
	memblock_free(NULL, 0);
	rust_memblock_test_fail_next(MEMBLOCK_TEST_PHYS_FREE);
	KUNIT_EXPECT_EQ(test, memblock_phys_free(0, 0), -ENOMEM);
	rust_memblock_test_fail_next(MEMBLOCK_TEST_MARK_NOINIT);
	KUNIT_EXPECT_EQ(test, memblock_reserved_mark_noinit(0, 0), -ENOMEM);
	rust_memblock_test_fail_next(MEMBLOCK_TEST_MARK_KERN);
	KUNIT_EXPECT_EQ(test, memblock_reserved_mark_kern(0, 0), -ENOMEM);

	KUNIT_EXPECT_EQ(test, rust_memblock_test_failure_count(), 5);
}

static void memblock_reservation_state_test_stage_controls(struct kunit *test)
{
	u32 stage;

	rust_memblock_test_reset();
	for (stage = 0; stage < MEMBLOCK_TEST_STAGE_COUNT; stage++) {
		KUNIT_EXPECT_FALSE(test, rust_memblock_test_stage(stage));
		KUNIT_EXPECT_EQ(test, rust_memblock_test_count(stage), 1);
	}

	KUNIT_EXPECT_EQ(test, rust_memblock_test_count(U32_MAX), 0);
	KUNIT_EXPECT_FALSE(test, rust_memblock_test_stage(U32_MAX));
	KUNIT_EXPECT_FALSE(test,
			   rust_memblock_test_stage(MEMBLOCK_TEST_STAGE_COUNT));

	rust_memblock_test_fail_next(MEMBLOCK_TEST_REMOVE_RANGE);
	KUNIT_EXPECT_TRUE(test,
			  rust_memblock_test_stage(MEMBLOCK_TEST_REMOVE_RANGE));
	KUNIT_EXPECT_FALSE(
		test, rust_memblock_test_stage(MEMBLOCK_TEST_REMOVE_RANGE));
	KUNIT_EXPECT_EQ(test, rust_memblock_test_failure_count(), 1);

	rust_memblock_test_reset();
	KUNIT_EXPECT_EQ(test, rust_memblock_test_failure_count(), 0);
	KUNIT_EXPECT_EQ(
		test, rust_memblock_test_count(MEMBLOCK_TEST_REMOVE_RANGE), 0);
}

static int memblock_observe_worker(void *unused)
{
	int index;

	for (index = 0; index < 64; index++)
		rust_memblock_test_observe_concurrent();

	atomic_inc(&worker_count);
	complete(&workers_done);
	return 0;
}

static void memblock_reservation_state_test_concurrent(struct kunit *test)
{
	struct task_struct *tasks[4];
	int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	rust_memblock_test_reset();
	atomic_set(&worker_count, 0);
	init_completion(&workers_done);

	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		tasks[index] = kthread_run(memblock_observe_worker, NULL,
					   "memblock-observe-%d", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		wait_for_completion(&workers_done);

	KUNIT_EXPECT_EQ(test, atomic_read(&worker_count), ARRAY_SIZE(tasks));
	for (index = 0; index < MEMBLOCK_TEST_STAGE_COUNT; index++)
		KUNIT_EXPECT_EQ(test, rust_memblock_test_count(index), 256);
}

static struct kunit_case memblock_reservation_state_test_cases[] = {
	KUNIT_CASE(memblock_reservation_state_test_reserve),
	KUNIT_CASE(memblock_reservation_state_test_zero_size),
	KUNIT_CASE(memblock_reservation_state_test_remove),
	KUNIT_CASE(memblock_reservation_state_test_mark_noinit),
	KUNIT_CASE(memblock_reservation_state_test_mark_kern),
	KUNIT_CASE(memblock_reservation_state_test_remove_policy),
	KUNIT_CASE(memblock_reservation_state_test_release_policy),
	KUNIT_CASE(memblock_reservation_state_test_production_empty),
	KUNIT_CASE(memblock_reservation_state_test_failure_injection),
	KUNIT_CASE(memblock_reservation_state_test_stage_controls),
	KUNIT_CASE(memblock_reservation_state_test_concurrent),
	{}
};

static struct kunit_suite memblock_reservation_state_test_suite = {
	.name = "memblock-reservation-state",
	.init = memblock_reservation_state_test_init,
	.test_cases = memblock_reservation_state_test_cases,
};

kunit_test_suite(memblock_reservation_state_test_suite);
