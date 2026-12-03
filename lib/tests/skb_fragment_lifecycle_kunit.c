// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/bpf.h>
#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/sched.h>
#include <linux/skb-fragment-lifecycle-rust.h>
#include <linux/skbuff.h>
#include <net/page_pool/helpers.h>

#define SKB_FRAGMENT_TEST_TIMEOUT (5 * HZ)
#define SKB_FRAGMENT_TEST_WORKERS 4
#define SKB_FRAGMENT_TEST_ITERATIONS 64
#define SKB_FRAGMENT_TEST_HEADROOM 32
#define SKB_FRAGMENT_TEST_LINEAR 64
#define SKB_FRAGMENT_TEST_FRAG_SIZE 2048

struct skb_fragment_test_worker {
	struct completion done;
	unsigned int errors;
};

static struct page_pool *skb_fragment_test_pool_create(void)
{
	struct page_pool_params params = {
		.order = 0,
		.pool_size = 32,
		.nid = NUMA_NO_NODE,
		.dma_dir = DMA_NONE,
	};

	return page_pool_create(&params);
}

static struct sk_buff *skb_fragment_test_paged_skb(struct kunit *test)
{
	struct sk_buff *skb;
	struct page *first;
	struct page *second;
	unsigned int i;

	skb = alloc_skb(256, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	memset(skb_put(skb, SKB_FRAGMENT_TEST_LINEAR), 0x5a,
	       SKB_FRAGMENT_TEST_LINEAR);

	first = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, first);
	second = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, second);

	for (i = 0; i < SKB_FRAGMENT_TEST_FRAG_SIZE; i++) {
		((unsigned char *)page_address(first))[i] = 0xa5;
		((unsigned char *)page_address(second))[i] = 0x3c;
	}
	skb_add_rx_frag(skb, 0, first, 0, SKB_FRAGMENT_TEST_FRAG_SIZE,
			PAGE_SIZE);
	skb_add_rx_frag(skb, 1, second, 0, SKB_FRAGMENT_TEST_FRAG_SIZE,
			PAGE_SIZE);
	return skb;
}

static void skb_fragment_test_coalesce(struct kunit *test)
{
	struct sk_buff *skb = alloc_skb(256, GFP_KERNEL);
	struct page *page;
	unsigned int len;
	unsigned int truesize;

	KUNIT_ASSERT_NOT_NULL(test, skb);
	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	skb_add_rx_frag(skb, 0, page, 0, 32, 64);
	len = skb->len;
	truesize = skb->truesize;

	skb_coalesce_rx_frag(skb, 0, 16, 32);
	KUNIT_EXPECT_EQ(test, 48U, skb_frag_size(&skb_shinfo(skb)->frags[0]));
	KUNIT_EXPECT_EQ(test, len + 16, skb->len);
	KUNIT_EXPECT_EQ(test, 48U, skb->data_len);
	KUNIT_EXPECT_EQ(test, truesize + 32, skb->truesize);
	consume_skb(skb);
}

static void skb_fragment_test_refill(struct kunit *test)
{
	struct page_frag pfrag = {};
	struct page *first;
	struct page *second;

	KUNIT_ASSERT_TRUE(test, skb_page_frag_refill(64, &pfrag, GFP_KERNEL));
	KUNIT_ASSERT_NOT_NULL(test, pfrag.page);
	KUNIT_EXPECT_GE(test, pfrag.size, 64U);
	first = pfrag.page;

	pfrag.offset = pfrag.size;
	KUNIT_ASSERT_TRUE(test, skb_page_frag_refill(64, &pfrag, GFP_KERNEL));
	KUNIT_EXPECT_PTR_EQ(test, first, pfrag.page);
	KUNIT_EXPECT_EQ(test, 0U, pfrag.offset);

	get_page(pfrag.page);
	pfrag.offset = pfrag.size;
	KUNIT_ASSERT_TRUE(test, skb_page_frag_refill(64, &pfrag, GFP_KERNEL));
	second = pfrag.page;
	KUNIT_EXPECT_PTR_NE(test, first, second);
	KUNIT_EXPECT_EQ(test, 0U, pfrag.offset);

	put_page(first);
	put_page(second);
}

static void skb_fragment_test_append(struct kunit *test)
{
	struct sk_buff *skb = alloc_skb(256, GFP_KERNEL);
	struct page *first;
	struct page *second;

	KUNIT_ASSERT_NOT_NULL(test, skb);
	first = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, first);
	second = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, second);

	KUNIT_ASSERT_EQ(test, 0,
			skb_append_pagefrags(skb, first, 0, 32, MAX_SKB_FRAGS));
	KUNIT_EXPECT_EQ(test, 1, skb_shinfo(skb)->nr_frags);
	KUNIT_ASSERT_EQ(test, 0,
			skb_append_pagefrags(skb, first, 32, 16,
					     MAX_SKB_FRAGS));
	KUNIT_EXPECT_EQ(test, 1, skb_shinfo(skb)->nr_frags);
	KUNIT_EXPECT_EQ(test, 48U, skb_frag_size(&skb_shinfo(skb)->frags[0]));

	KUNIT_EXPECT_EQ(test, -EMSGSIZE,
			skb_append_pagefrags(skb, second, 0, 16, 1));
	KUNIT_EXPECT_EQ(test, 1, skb_shinfo(skb)->nr_frags);
	KUNIT_ASSERT_EQ(test, 0,
			skb_append_pagefrags(skb, second, 0, 16,
					     MAX_SKB_FRAGS));
	KUNIT_EXPECT_EQ(test, 2, skb_shinfo(skb)->nr_frags);

	put_page(first);
	put_page(second);
	consume_skb(skb);
}

static void skb_fragment_test_alloc_paged(struct kunit *test)
{
	unsigned long maximum;
	struct sk_buff *skb;
	int errcode;

	maximum = MAX_SKB_FRAGS * (PAGE_SIZE << 2);
	errcode = 0;
	KUNIT_EXPECT_NULL(test, alloc_skb_with_frags(64, maximum + 1, 2,
						     &errcode, GFP_KERNEL));
	KUNIT_EXPECT_EQ(test, -EMSGSIZE, errcode);

	skb = alloc_skb_with_frags(64, 2 * PAGE_SIZE, 1, &errcode, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_EXPECT_EQ(test, -ENOBUFS, errcode);
	KUNIT_EXPECT_EQ(test, 1, skb_shinfo(skb)->nr_frags);
	KUNIT_EXPECT_EQ(test, 0U, skb->len);
	consume_skb(skb);

	skb = alloc_skb_with_frags(0, 64, 2, &errcode, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_EXPECT_GT(test, skb->truesize, 0U);
	KUNIT_EXPECT_EQ(test, 1, skb_shinfo(skb)->nr_frags);
	consume_skb(skb);
}

static void skb_fragment_test_page_pool_cow(struct kunit *test)
{
	struct page_pool *pool = skb_fragment_test_pool_create();
	struct sk_buff *skb;
	struct sk_buff *original;
	unsigned int original_len;
	unsigned int value;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(pool));
	skb = skb_fragment_test_paged_skb(test);
	original = skb;
	original_len = skb->len;
	KUNIT_ASSERT_EQ(test, 0,
			skb_pp_cow_data(pool, &skb,
					SKB_FRAGMENT_TEST_HEADROOM));
	KUNIT_ASSERT_PTR_NE(test, original, skb);
	KUNIT_EXPECT_EQ(test, original_len, skb->len);
	KUNIT_EXPECT_TRUE(test, skb->pp_recycle);
	KUNIT_EXPECT_GT(test, skb_shinfo(skb)->nr_frags, 0);

	KUNIT_ASSERT_EQ(test, 0,
			skb_copy_bits(skb, SKB_FRAGMENT_TEST_LINEAR + 128,
				      &value, sizeof(value)));
	KUNIT_EXPECT_EQ(test, 0xa5a5a5a5U, value);
	KUNIT_ASSERT_EQ(test, 0,
			skb_copy_bits(skb,
				      SKB_FRAGMENT_TEST_LINEAR +
					      SKB_FRAGMENT_TEST_FRAG_SIZE + 64,
				      &value, sizeof(value)));
	KUNIT_EXPECT_EQ(test, 0x3c3c3c3cU, value);

	consume_skb(skb);
	page_pool_destroy(pool);
}

static void skb_fragment_test_xdp_admission(struct kunit *test)
{
	struct page_pool *pool = skb_fragment_test_pool_create();
	struct bpf_prog_aux *aux;
	struct bpf_prog *prog;
	struct sk_buff *skb;
	struct sk_buff *original;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(pool));
	prog = kunit_kzalloc(test, sizeof(*prog), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, prog);
	aux = kunit_kzalloc(test, sizeof(*aux), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, aux);
	prog->aux = aux;

	skb = skb_fragment_test_paged_skb(test);
	original = skb;
	KUNIT_EXPECT_EQ(test, -EINVAL, skb_cow_data_for_xdp(pool, &skb, prog));
	KUNIT_EXPECT_PTR_EQ(test, original, skb);
	consume_skb(skb);

	aux->xdp_has_frags = true;
	skb = skb_fragment_test_paged_skb(test);
	KUNIT_ASSERT_EQ(test, 0, skb_cow_data_for_xdp(pool, &skb, prog));
	KUNIT_EXPECT_TRUE(test, skb->pp_recycle);
	consume_skb(skb);
	page_pool_destroy(pool);
}

static int skb_fragment_test_worker(void *data)
{
	struct skb_fragment_test_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < SKB_FRAGMENT_TEST_ITERATIONS;
	     iteration++) {
		struct page_frag pfrag = {};
		struct sk_buff *skb;
		struct page *page;

		if (!skb_page_frag_refill(64, &pfrag, GFP_KERNEL)) {
			worker->errors++;
			break;
		}

		skb = alloc_skb(256, GFP_KERNEL);
		page = alloc_page(GFP_KERNEL);
		if (!skb || !page) {
			if (skb)
				consume_skb(skb);
			if (page)
				put_page(page);
			put_page(pfrag.page);
			worker->errors++;
			break;
		}

		if (skb_append_pagefrags(skb, page, 0, 32, MAX_SKB_FRAGS)) {
			worker->errors++;
		} else {
			skb_coalesce_rx_frag(skb, 0, 16, 16);
			if (skb_frag_size(&skb_shinfo(skb)->frags[0]) != 48)
				worker->errors++;
		}

		put_page(page);
		consume_skb(skb);
		put_page(pfrag.page);
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void skb_fragment_test_concurrent(struct kunit *test)
{
	struct skb_fragment_test_worker workers[SKB_FRAGMENT_TEST_WORKERS] = {};
	struct task_struct *tasks[SKB_FRAGMENT_TEST_WORKERS] = {};
	unsigned int index;
	bool timed_out = false;

	for (index = 0; index < SKB_FRAGMENT_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(skb_fragment_test_worker,
					   &workers[index], "skb-frag-life-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < SKB_FRAGMENT_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 SKB_FRAGMENT_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < SKB_FRAGMENT_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, workers[index].errors);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#if defined(CONFIG_RUST_SKB_FRAGMENT_LIFECYCLE) && \
	defined(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)
static void skb_fragment_test_high_order_fallback(struct kunit *test)
{
	struct page_frag pfrag = {};
	unsigned int high_decision;
	unsigned int high_stage;
	unsigned int zero_success;
	unsigned int zero_stage;

	rust_skb_fragment_test_reset();
	rust_skb_fragment_test_force_high_order_failure();
	KUNIT_ASSERT_TRUE(test, skb_page_frag_refill(64, &pfrag, GFP_KERNEL));
	KUNIT_ASSERT_NOT_NULL(test, pfrag.page);
	KUNIT_EXPECT_EQ(test, (unsigned int)PAGE_SIZE, pfrag.size);
	high_stage = RUST_SKB_FRAGMENT_TEST_REFILL_HIGH_DECISION;
	zero_stage = RUST_SKB_FRAGMENT_TEST_REFILL_ZERO_SUCCESS;
	high_decision = rust_skb_fragment_test_count(high_stage);
	zero_success = rust_skb_fragment_test_count(zero_stage);
	KUNIT_EXPECT_GT(test, high_decision, 0);
	KUNIT_EXPECT_GT(test, zero_success, 0);
	put_page(pfrag.page);
	rust_skb_fragment_test_reset();
}

static void skb_fragment_test_failure_fixture(struct kunit *test,
					      unsigned int stage)
{
	if (stage <= RUST_SKB_FRAGMENT_TEST_COALESCE_PUBLISH) {
		struct sk_buff *skb = alloc_skb(256, GFP_KERNEL);
		struct page *page;

		KUNIT_ASSERT_NOT_NULL(test, skb);
		page = alloc_page(GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, page);
		skb_add_rx_frag(skb, 0, page, 0, 32, 64);
		skb_coalesce_rx_frag(skb, 0, 16, 16);
		consume_skb(skb);
		return;
	}

	if (stage <= RUST_SKB_FRAGMENT_TEST_REFILL_ZERO_SUCCESS) {
		struct page_frag pfrag = {};

		if (stage == RUST_SKB_FRAGMENT_TEST_REFILL_EXISTING ||
		    stage == RUST_SKB_FRAGMENT_TEST_REFILL_RESET) {
			KUNIT_ASSERT_TRUE(test,
					  skb_page_frag_refill(64, &pfrag,
							       GFP_KERNEL));
		}
		if (stage >= RUST_SKB_FRAGMENT_TEST_REFILL_ZERO_ALLOC &&
		    stage <= RUST_SKB_FRAGMENT_TEST_REFILL_ZERO_SUCCESS)
			rust_skb_fragment_test_force_high_order_failure();
		skb_page_frag_refill(64, &pfrag, GFP_KERNEL);
		if (pfrag.page)
			put_page(pfrag.page);
		return;
	}

	if (stage <= RUST_SKB_FRAGMENT_TEST_APPEND_LIMIT) {
		struct sk_buff *skb = alloc_skb(256, GFP_KERNEL);
		struct page *first;
		struct page *second;

		KUNIT_ASSERT_NOT_NULL(test, skb);
		first = alloc_page(GFP_KERNEL);
		second = alloc_page(GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, first);
		KUNIT_ASSERT_NOT_NULL(test, second);
		skb_append_pagefrags(skb, first, 0, 32, MAX_SKB_FRAGS);

		if (stage == RUST_SKB_FRAGMENT_TEST_APPEND_COALESCE)
			skb_append_pagefrags(skb, first, 32, 16, MAX_SKB_FRAGS);
		else if (stage == RUST_SKB_FRAGMENT_TEST_APPEND_LIMIT)
			skb_append_pagefrags(skb, second, 0, 16, 1);
		else
			skb_append_pagefrags(skb, second, 0, 16, MAX_SKB_FRAGS);

		put_page(first);
		put_page(second);
		consume_skb(skb);
		return;
	}

	if (stage <= RUST_SKB_FRAGMENT_TEST_ALLOC_PUBLISH) {
		struct sk_buff *skb;
		unsigned long data_len = 2 * PAGE_SIZE;
		int errcode;

		if (stage == RUST_SKB_FRAGMENT_TEST_ALLOC_VALIDATE)
			data_len = MAX_SKB_FRAGS * (PAGE_SIZE << 1) + 1;
		if (stage >= RUST_SKB_FRAGMENT_TEST_ALLOC_HIGH_FAILURE &&
		    stage <= RUST_SKB_FRAGMENT_TEST_ALLOC_ZERO)
			rust_skb_fragment_test_force_high_order_failure();
		skb = alloc_skb_with_frags(64, data_len, 1, &errcode,
					   GFP_KERNEL);
		if (skb)
			consume_skb(skb);
		return;
	}

	if (stage <= RUST_SKB_FRAGMENT_TEST_COW_PUBLISH) {
		struct page_pool *pool = skb_fragment_test_pool_create();
		struct sk_buff *skb;

		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(pool));
		skb = skb_fragment_test_paged_skb(test);
		if (stage == RUST_SKB_FRAGMENT_TEST_COW_VALIDATE)
			skb->len =
				SKB_WITH_OVERHEAD(PAGE_SIZE -
						  SKB_FRAGMENT_TEST_HEADROOM) +
				MAX_SKB_FRAGS * PAGE_SIZE + 1;
		if (skb_pp_cow_data(pool, &skb, SKB_FRAGMENT_TEST_HEADROOM) ==
		    0)
			consume_skb(skb);
		else
			consume_skb(skb);
		page_pool_destroy(pool);
		return;
	}

	{
		struct page_pool *pool = skb_fragment_test_pool_create();
		struct bpf_prog_aux *aux;
		struct bpf_prog *prog;
		struct sk_buff *skb;

		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(pool));
		prog = kunit_kzalloc(test, sizeof(*prog), GFP_KERNEL);
		aux = kunit_kzalloc(test, sizeof(*aux), GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, prog);
		KUNIT_ASSERT_NOT_NULL(test, aux);
		prog->aux = aux;
		aux->xdp_has_frags = stage ==
				     RUST_SKB_FRAGMENT_TEST_XDP_DISPATCH;
		skb = skb_fragment_test_paged_skb(test);
		if (skb_cow_data_for_xdp(pool, &skb, prog) == 0)
			consume_skb(skb);
		else
			consume_skb(skb);
		page_pool_destroy(pool);
	}
}

static void skb_fragment_test_failure_injection(struct kunit *test)
{
	unsigned int stage;

	for (stage = 0; stage < RUST_SKB_FRAGMENT_TEST_STAGE_COUNT; stage++) {
		rust_skb_fragment_test_reset();
		rust_skb_fragment_test_fail_next(stage);
		skb_fragment_test_failure_fixture(test, stage);
		KUNIT_EXPECT_GT_MSG(test, rust_skb_fragment_test_count(stage),
				    0, "stage=%u was not reached", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1,
				    rust_skb_fragment_test_failure_count(),
				    "stage=%u", stage);
		rust_skb_fragment_test_reset();
	}
}
#endif

static struct kunit_case skb_fragment_lifecycle_test_cases[] = {
	KUNIT_CASE(skb_fragment_test_coalesce),
	KUNIT_CASE(skb_fragment_test_refill),
	KUNIT_CASE(skb_fragment_test_append),
	KUNIT_CASE(skb_fragment_test_alloc_paged),
	KUNIT_CASE(skb_fragment_test_page_pool_cow),
	KUNIT_CASE(skb_fragment_test_xdp_admission),
	KUNIT_CASE_SLOW(skb_fragment_test_concurrent),
#if defined(CONFIG_RUST_SKB_FRAGMENT_LIFECYCLE) && \
	defined(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)
	KUNIT_CASE(skb_fragment_test_high_order_fallback),
	KUNIT_CASE(skb_fragment_test_failure_injection),
#endif
	{}
};

static struct kunit_suite skb_fragment_lifecycle_test_suite = {
	.name = "skb_fragment_lifecycle",
	.test_cases = skb_fragment_lifecycle_test_cases,
};

kunit_test_suite(skb_fragment_lifecycle_test_suite);

MODULE_DESCRIPTION("KUnit tests for skb fragment lifecycle policy");
MODULE_LICENSE("GPL");
