// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/device.h>
#include <linux/dma-map-ops.h>
#include <linux/dma-mapping-sync-state-rust.h>
#include <linux/dma-mapping.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/scatterlist.h>

#define DMA_MAPPING_TEST_MASK DMA_BIT_MASK(32)
#define DMA_MAPPING_TEST_SIZE PAGE_SIZE
#define DMA_MAPPING_TEST_ADDR (DMA_BIT_MASK(32) - PAGE_SIZE)
#define DMA_MAPPING_TEST_WORKERS 4
#define DMA_MAPPING_TEST_ITERATIONS 64

enum dma_mapping_test_stage {
	DMA_MAPPING_TEST_MAP_PHYS,
	DMA_MAPPING_TEST_MAP_PAGE,
	DMA_MAPPING_TEST_UNMAP_PHYS,
	DMA_MAPPING_TEST_UNMAP_PAGE,
	DMA_MAPPING_TEST_MAP_SG,
	DMA_MAPPING_TEST_MAP_SGTABLE,
	DMA_MAPPING_TEST_UNMAP_SG,
	DMA_MAPPING_TEST_MAP_RESOURCE,
	DMA_MAPPING_TEST_UNMAP_RESOURCE,
	DMA_MAPPING_TEST_SYNC_SINGLE_CPU,
	DMA_MAPPING_TEST_SYNC_SINGLE_DEVICE,
	DMA_MAPPING_TEST_SYNC_SG_CPU,
	DMA_MAPPING_TEST_SYNC_SG_DEVICE,
	DMA_MAPPING_TEST_NEED_SYNC,
	DMA_MAPPING_TEST_NEED_UNMAP,
	DMA_MAPPING_TEST_GET_SGTABLE,
	DMA_MAPPING_TEST_CAN_MMAP,
	DMA_MAPPING_TEST_MMAP,
	DMA_MAPPING_TEST_SETUP_NEED_SYNC,
	DMA_MAPPING_TEST_CONCURRENT,
};

struct dma_mapping_test_ctx;

struct dma_mapping_test_ops_state {
	atomic_t map_phys_calls;
	atomic_t unmap_phys_calls;
	atomic_t map_sg_calls;
	atomic_t unmap_sg_calls;
	atomic_t sync_single_cpu_calls;
	atomic_t sync_single_device_calls;
	atomic_t sync_sg_cpu_calls;
	atomic_t sync_sg_device_calls;
	atomic_t get_sgtable_calls;
	atomic_t mmap_calls;
	dma_addr_t map_phys_result;
	int map_sg_result;
	int get_sgtable_result;
	int mmap_result;
};

struct dma_mapping_test_ctx {
	struct device *dev;
	struct page *page;
	struct dma_mapping_test_ops_state ops;
	u64 dma_mask;
};

struct dma_mapping_test_worker {
	struct dma_mapping_test_ctx *ctx;
	struct completion *done;
	int errors;
};

static struct dma_mapping_test_ctx *
dma_mapping_test_ctx_from_dev(struct device *dev)
{
	return dev_get_drvdata(dev);
}

static void dma_mapping_test_use_ops(struct dma_mapping_test_ctx *ctx,
				     const struct dma_map_ops *ops)
{
	rust_dma_mapping_test_set_ops(ops);
	dev_clear_dma_skip_sync(ctx->dev);
}

static dma_addr_t dma_mapping_test_map_phys(struct device *dev,
					    phys_addr_t phys, size_t size,
					    enum dma_data_direction dir,
					    unsigned long attrs)
{
	struct dma_mapping_test_ctx *ctx = dma_mapping_test_ctx_from_dev(dev);

	(void)phys;
	(void)size;
	(void)dir;
	(void)attrs;
	atomic_inc(&ctx->ops.map_phys_calls);
	return ctx->ops.map_phys_result;
}

static void dma_mapping_test_unmap_phys(struct device *dev, dma_addr_t addr,
					size_t size,
					enum dma_data_direction dir,
					unsigned long attrs)
{
	struct dma_mapping_test_ctx *ctx = dma_mapping_test_ctx_from_dev(dev);

	(void)addr;
	(void)size;
	(void)dir;
	(void)attrs;
	atomic_inc(&ctx->ops.unmap_phys_calls);
}

static int dma_mapping_test_map_sg(struct device *dev, struct scatterlist *sg,
				   int nents, enum dma_data_direction dir,
				   unsigned long attrs)
{
	struct dma_mapping_test_ctx *ctx = dma_mapping_test_ctx_from_dev(dev);
	int index;

	(void)dir;
	(void)attrs;
	atomic_inc(&ctx->ops.map_sg_calls);
	if (ctx->ops.map_sg_result <= 0)
		return ctx->ops.map_sg_result;
	for (index = 0; index < nents; index++) {
		sg_dma_address(sg) = DMA_MAPPING_TEST_ADDR + index * PAGE_SIZE;
		sg_dma_len(sg) = sg->length;
		sg = sg_next(sg);
		if (!sg && index + 1 < nents)
			return -EINVAL;
	}
	return min(nents, ctx->ops.map_sg_result);
}

static void dma_mapping_test_unmap_sg(struct device *dev,
				      struct scatterlist *sg, int nents,
				      enum dma_data_direction dir,
				      unsigned long attrs)
{
	struct dma_mapping_test_ctx *ctx = dma_mapping_test_ctx_from_dev(dev);

	(void)sg;
	(void)nents;
	(void)dir;
	(void)attrs;
	atomic_inc(&ctx->ops.unmap_sg_calls);
}

static void dma_mapping_test_sync_single_for_cpu(struct device *dev,
						 dma_addr_t addr, size_t size,
						 enum dma_data_direction dir)
{
	struct dma_mapping_test_ctx *ctx = dma_mapping_test_ctx_from_dev(dev);

	(void)addr;
	(void)size;
	(void)dir;
	atomic_inc(&ctx->ops.sync_single_cpu_calls);
}

static void dma_mapping_test_sync_single_for_device(struct device *dev,
						    dma_addr_t addr,
						    size_t size,
						    enum dma_data_direction dir)
{
	struct dma_mapping_test_ctx *ctx = dma_mapping_test_ctx_from_dev(dev);

	(void)addr;
	(void)size;
	(void)dir;
	atomic_inc(&ctx->ops.sync_single_device_calls);
}

static void dma_mapping_test_sync_sg_for_cpu(struct device *dev,
					     struct scatterlist *sg, int nents,
					     enum dma_data_direction dir)
{
	struct dma_mapping_test_ctx *ctx = dma_mapping_test_ctx_from_dev(dev);

	(void)sg;
	(void)nents;
	(void)dir;
	atomic_inc(&ctx->ops.sync_sg_cpu_calls);
}

static void dma_mapping_test_sync_sg_for_device(struct device *dev,
						struct scatterlist *sg,
						int nents,
						enum dma_data_direction dir)
{
	struct dma_mapping_test_ctx *ctx = dma_mapping_test_ctx_from_dev(dev);

	(void)sg;
	(void)nents;
	(void)dir;
	atomic_inc(&ctx->ops.sync_sg_device_calls);
}

static int dma_mapping_test_get_sgtable(struct device *dev,
					struct sg_table *sgt, void *cpu_addr,
					dma_addr_t dma_addr, size_t size,
					unsigned long attrs)
{
	struct dma_mapping_test_ctx *ctx = dma_mapping_test_ctx_from_dev(dev);

	(void)sgt;
	(void)cpu_addr;
	(void)dma_addr;
	(void)size;
	(void)attrs;
	atomic_inc(&ctx->ops.get_sgtable_calls);
	return ctx->ops.get_sgtable_result;
}

static int dma_mapping_test_mmap(struct device *dev, struct vm_area_struct *vma,
				 void *cpu_addr, dma_addr_t dma_addr,
				 size_t size, unsigned long attrs)
{
	struct dma_mapping_test_ctx *ctx = dma_mapping_test_ctx_from_dev(dev);

	(void)vma;
	(void)cpu_addr;
	(void)dma_addr;
	(void)size;
	(void)attrs;
	atomic_inc(&ctx->ops.mmap_calls);
	return ctx->ops.mmap_result;
}

static const struct dma_map_ops dma_mapping_test_ops = {
	.map_phys = dma_mapping_test_map_phys,
	.unmap_phys = dma_mapping_test_unmap_phys,
	.map_sg = dma_mapping_test_map_sg,
	.unmap_sg = dma_mapping_test_unmap_sg,
	.sync_single_for_cpu = dma_mapping_test_sync_single_for_cpu,
	.sync_single_for_device = dma_mapping_test_sync_single_for_device,
	.sync_sg_for_cpu = dma_mapping_test_sync_sg_for_cpu,
	.sync_sg_for_device = dma_mapping_test_sync_sg_for_device,
	.get_sgtable = dma_mapping_test_get_sgtable,
	.mmap = dma_mapping_test_mmap,
};

static const struct dma_map_ops dma_mapping_test_empty_ops;

static void dma_mapping_test_device_unregister(void *data)
{
	root_device_unregister(data);
}

static void dma_mapping_test_page_free(void *data)
{
	__free_page(data);
}

static void dma_mapping_test_init(struct kunit *test)
{
	struct dma_mapping_test_ctx *ctx;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, ctx);

	ctx->dev = root_device_register("dma-mapping-sync-state-kunit");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, ctx->dev);
	ret = kunit_add_action_or_reset(
		test, dma_mapping_test_device_unregister, ctx->dev);
	KUNIT_ASSERT_EQ(test, ret, 0);

	ctx->page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, ctx->page);
	ret = kunit_add_action_or_reset(test, dma_mapping_test_page_free,
					ctx->page);
	KUNIT_ASSERT_EQ(test, ret, 0);

	dev_set_drvdata(ctx->dev, ctx);
	dma_mapping_test_use_ops(ctx, NULL);
	ctx->dev->dma_mask = &ctx->dma_mask;
	ret = dma_set_mask_and_coherent(ctx->dev, DMA_MAPPING_TEST_MASK);
	KUNIT_ASSERT_EQ(test, ret, 0);
	test->priv = ctx;
}

static void dma_mapping_test_prepare(struct kunit *test)
{
	struct dma_mapping_test_ctx *ctx;

	dma_mapping_test_init(test);
	ctx = test->priv;
	dma_mapping_test_use_ops(ctx, NULL);
	ctx->ops.map_phys_result = DMA_MAPPING_TEST_ADDR;
	ctx->ops.map_sg_result = 1;
	ctx->ops.get_sgtable_result = 0;
	ctx->ops.mmap_result = 0;
	atomic_set(&ctx->ops.map_phys_calls, 0);
	atomic_set(&ctx->ops.unmap_phys_calls, 0);
	atomic_set(&ctx->ops.map_sg_calls, 0);
	atomic_set(&ctx->ops.unmap_sg_calls, 0);
	atomic_set(&ctx->ops.sync_single_cpu_calls, 0);
	atomic_set(&ctx->ops.sync_single_device_calls, 0);
	atomic_set(&ctx->ops.sync_sg_cpu_calls, 0);
	atomic_set(&ctx->ops.sync_sg_device_calls, 0);
	atomic_set(&ctx->ops.get_sgtable_calls, 0);
	atomic_set(&ctx->ops.mmap_calls, 0);
	rust_dma_mapping_test_reset();
}

static void dma_mapping_test_coherent_admission(struct kunit *test)
{
	struct dma_mapping_test_ctx *ctx;
	struct sg_table sgt = {};
	struct scatterlist sg;
	int error;

	dma_mapping_test_prepare(test);
	ctx = test->priv;
	dma_mapping_test_use_ops(ctx, &dma_mapping_test_ops);
	sg_init_table(&sg, 1);
	sg_set_page(&sg, ctx->page, PAGE_SIZE, 0);
	sgt.sgl = &sg;
	sgt.orig_nents = 1;
	sgt.nents = UINT_MAX;

	error = dma_map_sgtable(ctx->dev, &sgt, DMA_BIDIRECTIONAL,
				DMA_ATTR_REQUIRE_COHERENT);
	KUNIT_EXPECT_EQ(test, error, 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.map_sg_calls), 1);
	KUNIT_EXPECT_EQ(test, sgt.nents, 1);
}

static void dma_mapping_test_sg_error_normalization(struct kunit *test)
{
	struct dma_mapping_test_ctx *ctx;
	struct sg_table sgt = {};
	struct scatterlist sg;
	unsigned int mapped;
	int error;

	dma_mapping_test_prepare(test);
	ctx = test->priv;
	dma_mapping_test_use_ops(ctx, &dma_mapping_test_ops);
	sg_init_table(&sg, 1);
	sg_set_page(&sg, ctx->page, PAGE_SIZE, 0);
	sgt.sgl = &sg;
	sgt.orig_nents = 1;
	sgt.nents = UINT_MAX;

	ctx->ops.map_sg_result = -EINVAL;
	mapped = dma_map_sg_attrs(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL, 0);
	KUNIT_EXPECT_EQ(test, mapped, 0);
	error = dma_map_sgtable(ctx->dev, &sgt, DMA_BIDIRECTIONAL, 0);
	KUNIT_EXPECT_EQ(test, error, -EINVAL);
	KUNIT_EXPECT_EQ(test, sgt.nents, UINT_MAX);

	ctx->ops.map_sg_result = 1;
	error = dma_map_sgtable(ctx->dev, &sgt, DMA_BIDIRECTIONAL, 0);
	KUNIT_EXPECT_EQ(test, error, 0);
	KUNIT_EXPECT_EQ(test, sgt.nents, 1);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.map_sg_calls), 3);
	KUNIT_EXPECT_EQ(
		test, rust_dma_mapping_test_count(DMA_MAPPING_TEST_MAP_SG), 3);
}

static void dma_mapping_test_query_routes(struct kunit *test)
{
	struct dma_mapping_test_ctx *ctx;
	struct vm_area_struct vma = {};
	struct sg_table sgt = {};
	int error;

	dma_mapping_test_prepare(test);
	ctx = test->priv;
	dma_mapping_test_use_ops(ctx, &dma_mapping_test_ops);
	ctx->ops.get_sgtable_result = -ENOMEM;
	ctx->ops.mmap_result = -EACCES;

	error = dma_get_sgtable_attrs(ctx->dev, &sgt, NULL,
				      DMA_MAPPING_TEST_ADDR, PAGE_SIZE, 0);
	KUNIT_EXPECT_EQ(test, error, -ENOMEM);
	KUNIT_EXPECT_TRUE(test, dma_can_mmap(ctx->dev));
	error = dma_mmap_attrs(ctx->dev, &vma, NULL, DMA_MAPPING_TEST_ADDR,
			       PAGE_SIZE, 0);
	KUNIT_EXPECT_EQ(test, error, -EACCES);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.get_sgtable_calls), 1);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.mmap_calls), 1);

	dma_mapping_test_use_ops(ctx, &dma_mapping_test_empty_ops);
	error = dma_get_sgtable_attrs(ctx->dev, &sgt, NULL,
				      DMA_MAPPING_TEST_ADDR, PAGE_SIZE, 0);
	KUNIT_EXPECT_EQ(test, error, -ENXIO);
	KUNIT_EXPECT_FALSE(test, dma_can_mmap(ctx->dev));
	error = dma_mmap_attrs(ctx->dev, &vma, NULL, DMA_MAPPING_TEST_ADDR,
			       PAGE_SIZE, 0);
	KUNIT_EXPECT_EQ(test, error, -ENXIO);
}

static void dma_mapping_test_route_selection(struct kunit *test)
{
	dma_mapping_test_prepare(test);

	KUNIT_EXPECT_EQ(test,
			rust_dma_mapping_test_route(true, true, true, true), 0);
	KUNIT_EXPECT_EQ(
		test, rust_dma_mapping_test_route(false, false, true, true), 0);
	KUNIT_EXPECT_EQ(
		test, rust_dma_mapping_test_route(false, true, false, true), 1);
	KUNIT_EXPECT_EQ(test,
			rust_dma_mapping_test_route(false, false, false, true),
			2);
	KUNIT_EXPECT_EQ(test,
			rust_dma_mapping_test_route(false, false, false, false),
			3);
	KUNIT_EXPECT_TRUE(test, rust_dma_mapping_test_require_coherent_allowed(
					true, DMA_ATTR_REQUIRE_COHERENT));
	KUNIT_EXPECT_TRUE(
		test, rust_dma_mapping_test_require_coherent_allowed(false, 0));
	KUNIT_EXPECT_FALSE(test, rust_dma_mapping_test_require_coherent_allowed(
					 false, DMA_ATTR_REQUIRE_COHERENT));
	KUNIT_EXPECT_EQ(
		test, rust_dma_mapping_test_count(DMA_MAPPING_TEST_CONCURRENT),
		5);
	KUNIT_EXPECT_EQ(test, rust_dma_mapping_test_count(U32_MAX), 0);
}

static void dma_mapping_test_failure_recovery(struct kunit *test)
{
	struct dma_mapping_test_ctx *ctx;
	struct scatterlist sg;
	dma_addr_t addr;
	u32 mapped;

	dma_mapping_test_prepare(test);
	ctx = test->priv;
	dma_mapping_test_use_ops(ctx, &dma_mapping_test_ops);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_MAP_PHYS);
	addr = dma_map_phys(ctx->dev, page_to_phys(ctx->page), PAGE_SIZE,
			    DMA_BIDIRECTIONAL, 0);
	KUNIT_EXPECT_EQ(test, addr, DMA_MAPPING_ERROR);
	KUNIT_EXPECT_EQ(test, rust_dma_mapping_test_failure_count(), 1);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.map_phys_calls), 0);

	addr = dma_map_phys(ctx->dev, page_to_phys(ctx->page), PAGE_SIZE,
			    DMA_BIDIRECTIONAL, 0);
	KUNIT_EXPECT_EQ(test, addr, DMA_MAPPING_TEST_ADDR);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.map_phys_calls), 1);

	sg_init_table(&sg, 1);
	sg_set_page(&sg, ctx->page, PAGE_SIZE, 0);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_MAP_SG);
	mapped = dma_map_sg_attrs(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL, 0);
	KUNIT_EXPECT_EQ(test, mapped, 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.map_sg_calls), 0);
	KUNIT_EXPECT_EQ(test, rust_dma_mapping_test_failure_count(), 2);
}

static void dma_mapping_test_page_admission(struct kunit *test)
{
	struct dma_mapping_test_ctx *ctx;
	dma_addr_t addr;

	dma_mapping_test_prepare(test);
	ctx = test->priv;
	dma_mapping_test_use_ops(ctx, &dma_mapping_test_ops);
	addr = dma_map_page_attrs(ctx->dev, ctx->page, 0, PAGE_SIZE,
				  DMA_BIDIRECTIONAL, DMA_ATTR_MMIO);
	KUNIT_EXPECT_EQ(test, addr, DMA_MAPPING_ERROR);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.map_phys_calls), 0);
	dma_unmap_page_attrs(ctx->dev, DMA_MAPPING_TEST_ADDR, PAGE_SIZE,
			     DMA_BIDIRECTIONAL, DMA_ATTR_MMIO);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.unmap_phys_calls), 0);

	addr = dma_map_phys(ctx->dev, page_to_phys(ctx->page), PAGE_SIZE,
			    DMA_BIDIRECTIONAL, DMA_ATTR_CC_SHARED);
	KUNIT_EXPECT_EQ(test, addr, DMA_MAPPING_ERROR);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.map_phys_calls), 0);
}

static void dma_mapping_test_ops_dispatch(struct kunit *test)
{
	struct dma_mapping_test_ctx *ctx;
	struct scatterlist sg;
	dma_addr_t addr;
	unsigned int mapped;

	dma_mapping_test_prepare(test);
	ctx = test->priv;
	dma_mapping_test_use_ops(ctx, &dma_mapping_test_ops);
	addr = dma_map_phys(ctx->dev, page_to_phys(ctx->page), PAGE_SIZE,
			    DMA_BIDIRECTIONAL, 0);
	KUNIT_EXPECT_EQ(test, addr, DMA_MAPPING_TEST_ADDR);
	dma_unmap_phys(ctx->dev, addr, PAGE_SIZE, DMA_BIDIRECTIONAL, 0);

	addr = dma_map_resource(ctx->dev, page_to_phys(ctx->page), PAGE_SIZE,
				DMA_BIDIRECTIONAL, 0);
	KUNIT_EXPECT_EQ(test, addr, DMA_MAPPING_TEST_ADDR);
	dma_unmap_resource(ctx->dev, addr, PAGE_SIZE, DMA_BIDIRECTIONAL, 0);

	sg_init_table(&sg, 1);
	sg_set_page(&sg, ctx->page, PAGE_SIZE, 0);
	mapped = dma_map_sg_attrs(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL, 0);
	KUNIT_EXPECT_EQ(test, mapped, 1);
	dma_unmap_sg_attrs(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL, 0);

	dma_sync_single_for_cpu(ctx->dev, DMA_MAPPING_TEST_ADDR, PAGE_SIZE,
				DMA_BIDIRECTIONAL);
	dma_sync_single_for_device(ctx->dev, DMA_MAPPING_TEST_ADDR, PAGE_SIZE,
				   DMA_BIDIRECTIONAL);
	dma_sync_sg_for_cpu(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL);
	dma_sync_sg_for_device(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL);

	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.map_phys_calls), 2);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.unmap_phys_calls), 2);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.map_sg_calls), 1);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.unmap_sg_calls), 1);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.sync_single_cpu_calls), 1);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.sync_single_device_calls),
			1);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.sync_sg_cpu_calls), 1);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.sync_sg_device_calls), 1);
}

static void dma_mapping_test_sync_policy(struct kunit *test)
{
	struct dma_mapping_test_ctx *ctx;

	dma_mapping_test_prepare(test);
	ctx = test->priv;
	dma_mapping_test_use_ops(ctx, &dma_mapping_test_empty_ops);
	dma_setup_need_sync(ctx->dev);
	KUNIT_EXPECT_TRUE(test, dev_dma_skip_sync(ctx->dev));
	KUNIT_EXPECT_TRUE(test, dma_need_unmap(ctx->dev));
	KUNIT_EXPECT_FALSE(test,
			   dma_need_sync(ctx->dev, DMA_MAPPING_TEST_ADDR));

	dma_mapping_test_use_ops(ctx, &dma_mapping_test_ops);
	dma_setup_need_sync(ctx->dev);
	KUNIT_EXPECT_FALSE(test, dev_dma_skip_sync(ctx->dev));
	KUNIT_EXPECT_TRUE(test, dma_need_unmap(ctx->dev));
	KUNIT_EXPECT_TRUE(test, dma_need_sync(ctx->dev, DMA_MAPPING_TEST_ADDR));

	dma_mapping_test_use_ops(ctx, NULL);
	dma_setup_need_sync(ctx->dev);
	KUNIT_EXPECT_EQ(test, dev_dma_skip_sync(ctx->dev),
			dev_is_dma_coherent(ctx->dev));
	KUNIT_EXPECT_EQ(test, dma_need_unmap(ctx->dev),
			IS_ENABLED(CONFIG_DMA_API_DEBUG));
}

static void dma_mapping_test_missing_callbacks(struct kunit *test)
{
	struct dma_mapping_test_ctx *ctx;
	struct scatterlist sg;
	dma_addr_t addr;

	dma_mapping_test_prepare(test);
	ctx = test->priv;
	dma_mapping_test_use_ops(ctx, &dma_mapping_test_empty_ops);
	addr = dma_map_phys(ctx->dev, page_to_phys(ctx->page), PAGE_SIZE,
			    DMA_BIDIRECTIONAL, 0);
	KUNIT_EXPECT_EQ(test, addr, DMA_MAPPING_ERROR);
	dma_unmap_phys(ctx->dev, DMA_MAPPING_TEST_ADDR, PAGE_SIZE,
		       DMA_BIDIRECTIONAL, 0);

	sg_init_table(&sg, 1);
	sg_set_page(&sg, ctx->page, PAGE_SIZE, 0);
	KUNIT_EXPECT_EQ(
		test, dma_map_sg_attrs(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL, 0),
		0);
	dma_unmap_sg_attrs(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL, 0);
}

static void dma_mapping_test_direct_mapping(struct kunit *test)
{
	struct dma_mapping_test_ctx *ctx;
	struct scatterlist sg;
	struct sg_table sgt = {};
	struct sg_table query = {};
	dma_addr_t addr;
	dma_addr_t coherent_addr;
	void *coherent;
	phys_addr_t phys;
	unsigned int mapped;
	int error;

	dma_mapping_test_prepare(test);
	ctx = test->priv;
	phys = page_to_phys(ctx->page);
	addr = dma_map_page_attrs(ctx->dev, ctx->page, 0, PAGE_SIZE,
				  DMA_BIDIRECTIONAL, 0);
	KUNIT_EXPECT_FALSE(test, dma_mapping_error(ctx->dev, addr));
	dma_unmap_page_attrs(ctx->dev, addr, PAGE_SIZE, DMA_BIDIRECTIONAL, 0);

	addr = dma_map_phys(ctx->dev, phys, PAGE_SIZE, DMA_BIDIRECTIONAL, 0);
	KUNIT_EXPECT_FALSE(test, dma_mapping_error(ctx->dev, addr));
	dma_unmap_phys(ctx->dev, addr, PAGE_SIZE, DMA_BIDIRECTIONAL, 0);

	addr = dma_map_resource(ctx->dev, phys, PAGE_SIZE, DMA_BIDIRECTIONAL,
				0);
	KUNIT_EXPECT_FALSE(test, dma_mapping_error(ctx->dev, addr));
	dma_unmap_resource(ctx->dev, addr, PAGE_SIZE, DMA_BIDIRECTIONAL, 0);

	sg_init_table(&sg, 1);
	sg_set_page(&sg, ctx->page, PAGE_SIZE, 0);
	mapped = dma_map_sg_attrs(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL, 0);
	KUNIT_ASSERT_GT(test, mapped, 0);
	dma_unmap_sg_attrs(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL, 0);

	sgt.sgl = &sg;
	sgt.orig_nents = 1;
	sgt.nents = UINT_MAX;
	error = dma_map_sgtable(ctx->dev, &sgt, DMA_BIDIRECTIONAL, 0);
	KUNIT_EXPECT_EQ(test, error, 0);
	KUNIT_EXPECT_GT(test, sgt.nents, 0);
	dma_unmap_sgtable(ctx->dev, &sgt, DMA_BIDIRECTIONAL, 0);

	coherent = dma_alloc_attrs(ctx->dev, PAGE_SIZE, &coherent_addr,
				   GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, coherent);
	error = dma_get_sgtable_attrs(ctx->dev, &query, coherent, coherent_addr,
				      PAGE_SIZE, 0);
	KUNIT_EXPECT_EQ(test, error, 0);
	if (!error)
		sg_free_table(&query);
	KUNIT_EXPECT_TRUE(test, dma_can_mmap(ctx->dev));
	dma_free_attrs(ctx->dev, PAGE_SIZE, coherent, coherent_addr, 0);
}

static void dma_mapping_test_stage_injection(struct kunit *test)
{
	struct dma_mapping_test_ctx *ctx;
	struct scatterlist sg;
	struct sg_table sgt = {};
	bool need;

	dma_mapping_test_prepare(test);
	ctx = test->priv;
	dma_mapping_test_use_ops(ctx, &dma_mapping_test_ops);
	sg_init_table(&sg, 1);
	sg_set_page(&sg, ctx->page, PAGE_SIZE, 0);
	sgt.sgl = &sg;
	sgt.orig_nents = 1;

	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_MAP_PHYS);
	KUNIT_EXPECT_EQ(test,
			dma_map_phys(ctx->dev, page_to_phys(ctx->page),
				     PAGE_SIZE, DMA_BIDIRECTIONAL, 0),
			DMA_MAPPING_ERROR);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_MAP_PAGE);
	KUNIT_EXPECT_EQ(test,
			dma_map_page_attrs(ctx->dev, ctx->page, 0, PAGE_SIZE,
					   DMA_BIDIRECTIONAL, 0),
			DMA_MAPPING_ERROR);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_UNMAP_PAGE);
	dma_unmap_page_attrs(ctx->dev, DMA_MAPPING_TEST_ADDR, PAGE_SIZE,
			     DMA_BIDIRECTIONAL, 0);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_UNMAP_PHYS);
	dma_unmap_phys(ctx->dev, DMA_MAPPING_TEST_ADDR, PAGE_SIZE,
		       DMA_BIDIRECTIONAL, 0);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_MAP_SGTABLE);
	KUNIT_EXPECT_EQ(test,
			dma_map_sgtable(ctx->dev, &sgt, DMA_BIDIRECTIONAL, 0),
			-EIO);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_MAP_SG);
	KUNIT_EXPECT_EQ(
		test, dma_map_sg_attrs(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL, 0),
		0);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_UNMAP_SG);
	dma_unmap_sg_attrs(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL, 0);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_MAP_RESOURCE);
	KUNIT_EXPECT_EQ(test,
			dma_map_resource(ctx->dev, page_to_phys(ctx->page),
					 PAGE_SIZE, DMA_BIDIRECTIONAL, 0),
			DMA_MAPPING_ERROR);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_UNMAP_RESOURCE);
	dma_unmap_resource(ctx->dev, DMA_MAPPING_TEST_ADDR, PAGE_SIZE,
			   DMA_BIDIRECTIONAL, 0);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_SYNC_SINGLE_CPU);
	dma_sync_single_for_cpu(ctx->dev, DMA_MAPPING_TEST_ADDR, PAGE_SIZE,
				DMA_BIDIRECTIONAL);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_SYNC_SINGLE_DEVICE);
	dma_sync_single_for_device(ctx->dev, DMA_MAPPING_TEST_ADDR, PAGE_SIZE,
				   DMA_BIDIRECTIONAL);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_SYNC_SG_CPU);
	dma_sync_sg_for_cpu(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_SYNC_SG_DEVICE);
	dma_sync_sg_for_device(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_NEED_SYNC);
	KUNIT_EXPECT_FALSE(test,
			   __dma_need_sync(ctx->dev, DMA_MAPPING_TEST_ADDR));
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_NEED_UNMAP);
	KUNIT_EXPECT_TRUE(test, dma_need_unmap(ctx->dev));
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_GET_SGTABLE);
	KUNIT_EXPECT_EQ(test,
			dma_get_sgtable_attrs(ctx->dev, &sgt, NULL,
					      DMA_MAPPING_TEST_ADDR, PAGE_SIZE,
					      0),
			-ENXIO);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_CAN_MMAP);
	KUNIT_EXPECT_FALSE(test, dma_can_mmap(ctx->dev));
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_MMAP);
	KUNIT_EXPECT_EQ(test,
			dma_mmap_attrs(ctx->dev, NULL, NULL,
				       DMA_MAPPING_TEST_ADDR, PAGE_SIZE, 0),
			-ENXIO);
	dev_clear_dma_skip_sync(ctx->dev);
	rust_dma_mapping_test_fail_next(DMA_MAPPING_TEST_SETUP_NEED_SYNC);
	dma_setup_need_sync(ctx->dev);
	need = dev_dma_skip_sync(ctx->dev);
	KUNIT_EXPECT_FALSE(test, need);

	KUNIT_EXPECT_EQ(test, rust_dma_mapping_test_failure_count(), 19);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.map_phys_calls), 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.unmap_phys_calls), 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.map_sg_calls), 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.unmap_sg_calls), 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.sync_single_cpu_calls), 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.sync_single_device_calls),
			0);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.sync_sg_cpu_calls), 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.sync_sg_device_calls), 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.get_sgtable_calls), 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->ops.mmap_calls), 0);
}

static void dma_mapping_test_stage_coverage(struct kunit *test)
{
	static const u32 expected[] = {
		[DMA_MAPPING_TEST_MAP_PHYS] = 3,
		[DMA_MAPPING_TEST_MAP_PAGE] = 1,
		[DMA_MAPPING_TEST_UNMAP_PHYS] = 3,
		[DMA_MAPPING_TEST_UNMAP_PAGE] = 1,
		[DMA_MAPPING_TEST_MAP_SG] = 2,
		[DMA_MAPPING_TEST_MAP_SGTABLE] = 1,
		[DMA_MAPPING_TEST_UNMAP_SG] = 1,
		[DMA_MAPPING_TEST_MAP_RESOURCE] = 1,
		[DMA_MAPPING_TEST_UNMAP_RESOURCE] = 1,
		[DMA_MAPPING_TEST_SYNC_SINGLE_CPU] = 1,
		[DMA_MAPPING_TEST_SYNC_SINGLE_DEVICE] = 1,
		[DMA_MAPPING_TEST_SYNC_SG_CPU] = 1,
		[DMA_MAPPING_TEST_SYNC_SG_DEVICE] = 1,
		[DMA_MAPPING_TEST_NEED_SYNC] = 1,
		[DMA_MAPPING_TEST_NEED_UNMAP] = 1,
		[DMA_MAPPING_TEST_GET_SGTABLE] = 1,
		[DMA_MAPPING_TEST_CAN_MMAP] = 1,
		[DMA_MAPPING_TEST_MMAP] = 1,
		[DMA_MAPPING_TEST_SETUP_NEED_SYNC] = 1,
	};
	struct dma_mapping_test_ctx *ctx;
	struct scatterlist sg;
	struct sg_table sgt = {};
	unsigned int index;

	dma_mapping_test_prepare(test);
	ctx = test->priv;
	dma_mapping_test_use_ops(ctx, &dma_mapping_test_ops);
	sg_init_table(&sg, 1);
	sg_set_page(&sg, ctx->page, PAGE_SIZE, 0);
	sgt.sgl = &sg;
	sgt.orig_nents = 1;

	(void)dma_map_phys(ctx->dev, page_to_phys(ctx->page), PAGE_SIZE,
			   DMA_BIDIRECTIONAL, 0);
	(void)dma_map_page_attrs(ctx->dev, ctx->page, 0, PAGE_SIZE,
				 DMA_BIDIRECTIONAL, 0);
	dma_unmap_phys(ctx->dev, DMA_MAPPING_TEST_ADDR, PAGE_SIZE,
		       DMA_BIDIRECTIONAL, 0);
	dma_unmap_page_attrs(ctx->dev, DMA_MAPPING_TEST_ADDR, PAGE_SIZE,
			     DMA_BIDIRECTIONAL, 0);
	(void)dma_map_sg_attrs(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL, 0);
	(void)dma_map_sgtable(ctx->dev, &sgt, DMA_BIDIRECTIONAL, 0);
	dma_unmap_sg_attrs(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL, 0);
	(void)dma_map_resource(ctx->dev, page_to_phys(ctx->page), PAGE_SIZE,
			       DMA_BIDIRECTIONAL, 0);
	dma_unmap_resource(ctx->dev, DMA_MAPPING_TEST_ADDR, PAGE_SIZE,
			   DMA_BIDIRECTIONAL, 0);
	dma_sync_single_for_cpu(ctx->dev, DMA_MAPPING_TEST_ADDR, PAGE_SIZE,
				DMA_BIDIRECTIONAL);
	dma_sync_single_for_device(ctx->dev, DMA_MAPPING_TEST_ADDR, PAGE_SIZE,
				   DMA_BIDIRECTIONAL);
	dma_sync_sg_for_cpu(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL);
	dma_sync_sg_for_device(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL);
	(void)__dma_need_sync(ctx->dev, DMA_MAPPING_TEST_ADDR);
	(void)dma_need_unmap(ctx->dev);
	(void)dma_get_sgtable_attrs(ctx->dev, &sgt, NULL, DMA_MAPPING_TEST_ADDR,
				    PAGE_SIZE, 0);
	(void)dma_can_mmap(ctx->dev);
	(void)dma_mmap_attrs(ctx->dev, NULL, NULL, DMA_MAPPING_TEST_ADDR,
			     PAGE_SIZE, 0);
	dma_setup_need_sync(ctx->dev);

	for (index = 0; index < ARRAY_SIZE(expected); index++)
		KUNIT_EXPECT_EQ(test, rust_dma_mapping_test_count(index),
				expected[index]);
}

static int dma_mapping_test_worker(void *data)
{
	struct dma_mapping_test_worker *worker = data;
	struct dma_mapping_test_ctx *ctx = worker->ctx;
	struct scatterlist sg;
	dma_addr_t addr;
	unsigned int index;

	for (index = 0; index < DMA_MAPPING_TEST_ITERATIONS; index++) {
		addr = dma_map_phys(ctx->dev, page_to_phys(ctx->page),
				    PAGE_SIZE, DMA_BIDIRECTIONAL, 0);
		if (dma_mapping_error(ctx->dev, addr)) {
			worker->errors++;
			break;
		}
		dma_unmap_phys(ctx->dev, addr, PAGE_SIZE, DMA_BIDIRECTIONAL, 0);

		sg_init_table(&sg, 1);
		sg_set_page(&sg, ctx->page, PAGE_SIZE, 0);
		if (!dma_map_sg_attrs(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL, 0)) {
			worker->errors++;
			break;
		}
		dma_unmap_sg_attrs(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL, 0);
		dma_sync_single_for_cpu(ctx->dev, addr, PAGE_SIZE,
					DMA_BIDIRECTIONAL);
		dma_sync_single_for_device(ctx->dev, addr, PAGE_SIZE,
					   DMA_BIDIRECTIONAL);
		dma_sync_sg_for_cpu(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL);
		dma_sync_sg_for_device(ctx->dev, &sg, 1, DMA_BIDIRECTIONAL);
		rust_dma_mapping_test_observe_concurrent();
	}
	complete(worker->done);
	return 0;
}

static void dma_mapping_test_concurrent_workers(struct kunit *test)
{
	struct dma_mapping_test_ctx *ctx;
	struct dma_mapping_test_worker workers[DMA_MAPPING_TEST_WORKERS];
	struct task_struct *tasks[DMA_MAPPING_TEST_WORKERS];
	struct completion done;
	unsigned int index;
	u32 operations = DMA_MAPPING_TEST_WORKERS * DMA_MAPPING_TEST_ITERATIONS;

	dma_mapping_test_prepare(test);
	ctx = test->priv;
	dma_mapping_test_use_ops(ctx, &dma_mapping_test_ops);
	init_completion(&done);
	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		workers[index].ctx = ctx;
		workers[index].done = &done;
		workers[index].errors = 0;
		tasks[index] = kthread_run(dma_mapping_test_worker,
					   &workers[index],
					   "dma-mapping-worker-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}
	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		wait_for_completion(&done);
	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		KUNIT_EXPECT_EQ(test, workers[index].errors, 0);

	KUNIT_EXPECT_EQ(test,
			rust_dma_mapping_test_count(DMA_MAPPING_TEST_MAP_PHYS),
			operations);
	KUNIT_EXPECT_EQ(
		test, rust_dma_mapping_test_count(DMA_MAPPING_TEST_UNMAP_PHYS),
		operations);
	KUNIT_EXPECT_EQ(test,
			rust_dma_mapping_test_count(DMA_MAPPING_TEST_MAP_SG),
			operations);
	KUNIT_EXPECT_EQ(test,
			rust_dma_mapping_test_count(DMA_MAPPING_TEST_UNMAP_SG),
			operations);
	KUNIT_EXPECT_EQ(
		test,
		rust_dma_mapping_test_count(DMA_MAPPING_TEST_SYNC_SINGLE_CPU),
		operations);
	KUNIT_EXPECT_EQ(test,
			rust_dma_mapping_test_count(
				DMA_MAPPING_TEST_SYNC_SINGLE_DEVICE),
			operations);
	KUNIT_EXPECT_EQ(
		test, rust_dma_mapping_test_count(DMA_MAPPING_TEST_SYNC_SG_CPU),
		operations);
	KUNIT_EXPECT_EQ(
		test,
		rust_dma_mapping_test_count(DMA_MAPPING_TEST_SYNC_SG_DEVICE),
		operations);
	KUNIT_EXPECT_EQ(
		test, rust_dma_mapping_test_count(DMA_MAPPING_TEST_CONCURRENT),
		operations);
}

static void dma_mapping_test_entry_counts(struct kunit *test)
{
	dma_mapping_test_prepare(test);
	KUNIT_EXPECT_EQ(test,
			rust_dma_mapping_test_count(DMA_MAPPING_TEST_MAP_PHYS),
			0);
	KUNIT_EXPECT_EQ(
		test, rust_dma_mapping_test_count(DMA_MAPPING_TEST_CONCURRENT),
		0);
}

static struct kunit_case dma_mapping_test_cases[] = {
	KUNIT_CASE(dma_mapping_test_coherent_admission),
	KUNIT_CASE(dma_mapping_test_sg_error_normalization),
	KUNIT_CASE(dma_mapping_test_query_routes),
	KUNIT_CASE(dma_mapping_test_route_selection),
	KUNIT_CASE(dma_mapping_test_failure_recovery),
	KUNIT_CASE(dma_mapping_test_page_admission),
	KUNIT_CASE(dma_mapping_test_ops_dispatch),
	KUNIT_CASE(dma_mapping_test_sync_policy),
	KUNIT_CASE(dma_mapping_test_missing_callbacks),
	KUNIT_CASE(dma_mapping_test_direct_mapping),
	KUNIT_CASE(dma_mapping_test_stage_injection),
	KUNIT_CASE(dma_mapping_test_stage_coverage),
	KUNIT_CASE(dma_mapping_test_concurrent_workers),
	KUNIT_CASE(dma_mapping_test_entry_counts),
	{}
};

static struct kunit_suite dma_mapping_test_suite = {
	.name = "dma-mapping-sync-state",
	.test_cases = dma_mapping_test_cases,
};

kunit_test_suite(dma_mapping_test_suite);
