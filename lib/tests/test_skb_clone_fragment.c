// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/init.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/module.h>
#include <linux/sched.h>
#include <linux/skb-clone-fragment-rust.h>
#include <linux/skbuff.h>

#define SKB_CLONE_FRAGMENT_TIMEOUT (5 * HZ)
#define SKB_CLONE_FRAGMENT_WORKERS 4
#define SKB_CLONE_FRAGMENT_CYCLES 64

struct skb_clone_fragment_fixture {
	struct sk_buff *skb;
	struct sk_buff *child;
	struct page *pages[2];
};

struct skb_clone_fragment_worker {
	struct completion done;
	atomic_t errors;
};

static void
skb_clone_fragment_fixture_alloc(struct kunit *test,
				 struct skb_clone_fragment_fixture *fixture,
				 unsigned int linear, unsigned int first,
				 unsigned int second, bool with_child)
{
	unsigned int index;

	memset(fixture, 0, sizeof(*fixture));
	fixture->skb = alloc_skb(linear + 512, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture->skb);
	skb_reserve(fixture->skb, 64);
	if (linear)
		skb_put_zero(fixture->skb, linear);

	for (index = 0; index < 2; index++) {
		unsigned int length = index ? second : first;

		if (!length)
			continue;
		fixture->pages[index] = alloc_page(GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, fixture->pages[index]);
		memset(page_address(fixture->pages[index]), 0x30 + index,
		       PAGE_SIZE);
		skb_add_rx_frag(fixture->skb, index, fixture->pages[index], 0,
				length, PAGE_SIZE);
	}

	if (!with_child)
		return;
	fixture->child = alloc_skb(128, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture->child);
	skb_put_u8(fixture->child, 0xa5);
	fixture->child->next = NULL;
	skb_shinfo(fixture->skb)->frag_list = fixture->child;
	fixture->skb->len += fixture->child->len;
	fixture->skb->data_len += fixture->child->len;
	fixture->skb->truesize += fixture->child->truesize;
}

static void skb_clone_fragment_test_private_copy(struct kunit *test)
{
	struct skb_clone_fragment_fixture fixture;
	struct sk_buff *copy;
	unsigned int first_refs;
	unsigned int second_refs;
	refcount_t child_users;

	skb_clone_fragment_fixture_alloc(test, &fixture, 48, 64, 32, true);
	first_refs = page_ref_count(fixture.pages[0]);
	second_refs = page_ref_count(fixture.pages[1]);
	child_users = fixture.child->users;

	copy = pskb_copy_for_clone(fixture.skb, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, copy);
	KUNIT_EXPECT_PTR_NE(test, fixture.skb->head, copy->head);
	KUNIT_EXPECT_EQ(test, fixture.skb->len, copy->len);
	KUNIT_EXPECT_EQ(test, fixture.skb->data_len, copy->data_len);
	KUNIT_EXPECT_EQ(test, skb_shinfo(fixture.skb)->nr_frags,
			skb_shinfo(copy)->nr_frags);
	KUNIT_EXPECT_EQ(test, first_refs + 1, page_ref_count(fixture.pages[0]));
	KUNIT_EXPECT_EQ(test, second_refs + 1,
			page_ref_count(fixture.pages[1]));
	KUNIT_EXPECT_EQ(test, refcount_read(&child_users) + 1,
			refcount_read(&fixture.child->users));
	KUNIT_EXPECT_PTR_EQ(test, fixture.child, skb_shinfo(copy)->frag_list);
	KUNIT_EXPECT_TRUE(test, copy->fclone == SKB_FCLONE_ORIG);

	consume_skb(copy);
	KUNIT_EXPECT_EQ(test, first_refs, page_ref_count(fixture.pages[0]));
	KUNIT_EXPECT_EQ(test, second_refs, page_ref_count(fixture.pages[1]));
	KUNIT_EXPECT_EQ(test, refcount_read(&child_users),
			refcount_read(&fixture.child->users));
	consume_skb(fixture.skb);
}

static void skb_clone_fragment_test_expand_head(struct kunit *test)
{
	struct skb_clone_fragment_fixture fixture;
	struct sk_buff *clone;
	struct skb_shared_info *source_info;
	struct skb_shared_info *clone_info;
	unsigned int first_refs;
	unsigned int second_refs;
	refcount_t child_users;

	skb_clone_fragment_fixture_alloc(test, &fixture, 32, 64, 32, true);
	first_refs = page_ref_count(fixture.pages[0]);
	second_refs = page_ref_count(fixture.pages[1]);
	child_users = fixture.child->users;
	clone = skb_clone(fixture.skb, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, clone);
	KUNIT_EXPECT_TRUE(test, skb_cloned(fixture.skb));

	KUNIT_ASSERT_EQ(test, 0, pskb_expand_head(clone, 32, 16, GFP_KERNEL));
	KUNIT_EXPECT_FALSE(test, skb_cloned(clone));
	KUNIT_EXPECT_PTR_NE(test, fixture.skb->head, clone->head);
	KUNIT_EXPECT_EQ(test, fixture.skb->len, clone->len);
	KUNIT_EXPECT_EQ(test, fixture.skb->data_len, clone->data_len);
	KUNIT_EXPECT_EQ(test, first_refs + 1, page_ref_count(fixture.pages[0]));
	KUNIT_EXPECT_EQ(test, second_refs + 1,
			page_ref_count(fixture.pages[1]));
	KUNIT_EXPECT_EQ(test, refcount_read(&child_users) + 1,
			refcount_read(&fixture.child->users));

	source_info = skb_shinfo(fixture.skb);
	clone_info = skb_shinfo(clone);
	KUNIT_EXPECT_EQ(test, source_info->nr_frags, clone_info->nr_frags);
	KUNIT_EXPECT_PTR_EQ(test, source_info->frag_list,
			    clone_info->frag_list);

	consume_skb(clone);
	consume_skb(fixture.skb);
}

static void skb_clone_fragment_test_unclone_keep(struct kunit *test)
{
	struct skb_clone_fragment_fixture fixture;
	struct sk_buff *clone;
	unsigned int saved_truesize;

	skb_clone_fragment_fixture_alloc(test, &fixture, 32, 48, 48, false);
	clone = skb_clone(fixture.skb, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, clone);
	saved_truesize = clone->truesize;

	KUNIT_ASSERT_EQ(test, 0, skb_unclone_keeptruesize(clone, GFP_KERNEL));
	KUNIT_EXPECT_FALSE(test, skb_cloned(clone));
	KUNIT_EXPECT_EQ(test, saved_truesize, clone->truesize);
	KUNIT_EXPECT_EQ(test, 2, skb_shinfo(clone)->nr_frags);
	KUNIT_EXPECT_EQ(test, 48, skb_frag_size(&skb_shinfo(clone)->frags[0]));
	KUNIT_EXPECT_EQ(test, 48, skb_frag_size(&skb_shinfo(clone)->frags[1]));

	consume_skb(clone);
	consume_skb(fixture.skb);
}

static void skb_clone_fragment_test_copy_expand(struct kunit *test)
{
	struct skb_clone_fragment_fixture fixture;
	struct sk_buff *copy;
	u8 data[256] = {};

	skb_clone_fragment_fixture_alloc(test, &fixture, 64, 64, 32, false);
	copy = skb_copy_expand(fixture.skb, 96, 32, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, copy);
	KUNIT_EXPECT_TRUE(test, skb_is_nonlinear(fixture.skb));
	KUNIT_EXPECT_FALSE(test, skb_is_nonlinear(copy));
	KUNIT_EXPECT_EQ(test, 96, skb_headroom(copy));
	KUNIT_EXPECT_GE(test, skb_tailroom(copy), 32);
	KUNIT_EXPECT_EQ(test, fixture.skb->len, copy->len);
	KUNIT_ASSERT_EQ(test, 0,
			skb_copy_bits(copy, 0, data, fixture.skb->len));
	KUNIT_EXPECT_EQ(test, 0x30, data[64]);
	KUNIT_EXPECT_EQ(test, 0x31, data[128]);

	consume_skb(copy);
	consume_skb(fixture.skb);
}

static void skb_clone_fragment_test_split_header(struct kunit *test)
{
	struct skb_clone_fragment_fixture fixture;
	struct sk_buff *tail;

	skb_clone_fragment_fixture_alloc(test, &fixture, 128, 64, 64, false);
	tail = alloc_skb(256, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, tail);

	skb_split(fixture.skb, tail, 96);
	KUNIT_EXPECT_EQ(test, 96, fixture.skb->len);
	KUNIT_EXPECT_EQ(test, 0, fixture.skb->data_len);
	KUNIT_EXPECT_EQ(test, 0, skb_shinfo(fixture.skb)->nr_frags);
	KUNIT_EXPECT_EQ(test, 160, tail->len);
	KUNIT_EXPECT_EQ(test, 128, tail->data_len);
	KUNIT_EXPECT_EQ(test, 2, skb_shinfo(tail)->nr_frags);

	consume_skb(tail);
	consume_skb(fixture.skb);
}

static void skb_clone_fragment_test_split_paged(struct kunit *test)
{
	struct skb_clone_fragment_fixture fixture;
	struct sk_buff *tail;
	unsigned int refs;

	skb_clone_fragment_fixture_alloc(test, &fixture, 128, 64, 64, false);
	tail = alloc_skb(256, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, tail);
	refs = page_ref_count(fixture.pages[0]);

	skb_split(fixture.skb, tail, 160);
	KUNIT_EXPECT_EQ(test, 160, fixture.skb->len);
	KUNIT_EXPECT_EQ(test, 32, fixture.skb->data_len);
	KUNIT_EXPECT_EQ(test, 1, skb_shinfo(fixture.skb)->nr_frags);
	KUNIT_EXPECT_EQ(test, 32,
			skb_frag_size(&skb_shinfo(fixture.skb)->frags[0]));
	KUNIT_EXPECT_EQ(test, 96, tail->len);
	KUNIT_EXPECT_EQ(test, 96, tail->data_len);
	KUNIT_EXPECT_EQ(test, 2, skb_shinfo(tail)->nr_frags);
	KUNIT_EXPECT_EQ(test, 32, skb_frag_size(&skb_shinfo(tail)->frags[0]));
	KUNIT_EXPECT_EQ(test, refs + 1, page_ref_count(fixture.pages[0]));

	consume_skb(tail);
	consume_skb(fixture.skb);
}

static void skb_clone_fragment_test_shift_full(struct kunit *test)
{
	struct skb_clone_fragment_fixture fixture;
	struct sk_buff *target;

	skb_clone_fragment_fixture_alloc(test, &fixture, 0, 64, 32, false);
	target = alloc_skb(256, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, target);

	KUNIT_EXPECT_EQ(test, 96,
			skb_shift(target, fixture.skb, fixture.skb->len));
	KUNIT_EXPECT_EQ(test, 96, target->len);
	KUNIT_EXPECT_EQ(test, 2, skb_shinfo(target)->nr_frags);
	KUNIT_EXPECT_EQ(test, 0, fixture.skb->len);
	KUNIT_EXPECT_EQ(test, 0, skb_shinfo(fixture.skb)->nr_frags);

	consume_skb(target);
	consume_skb(fixture.skb);
}

static void skb_clone_fragment_test_shift_partial(struct kunit *test)
{
	struct skb_clone_fragment_fixture fixture;
	struct sk_buff *target;

	skb_clone_fragment_fixture_alloc(test, &fixture, 0, 64, 32, false);
	target = alloc_skb(256, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, target);

	KUNIT_EXPECT_EQ(test, 32, skb_shift(target, fixture.skb, 32));
	KUNIT_EXPECT_EQ(test, 32, target->len);
	KUNIT_EXPECT_EQ(test, 1, skb_shinfo(target)->nr_frags);
	KUNIT_EXPECT_EQ(test, 64, fixture.skb->len);
	KUNIT_EXPECT_EQ(test, 2, skb_shinfo(fixture.skb)->nr_frags);
	KUNIT_EXPECT_EQ(test, 32,
			skb_frag_size(&skb_shinfo(fixture.skb)->frags[0]));
	KUNIT_EXPECT_EQ(test, 32,
			skb_frag_off(&skb_shinfo(fixture.skb)->frags[0]));

	consume_skb(target);
	consume_skb(fixture.skb);
}

static void skb_clone_fragment_test_shift_merge(struct kunit *test)
{
	struct skb_clone_fragment_fixture fixture;
	struct sk_buff *target;
	struct page *page;

	memset(&fixture, 0, sizeof(fixture));
	fixture.skb = alloc_skb(256, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture.skb);
	target = alloc_skb(256, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, target);
	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	get_page(page);
	skb_add_rx_frag(target, 0, page, 0, 32, PAGE_SIZE);
	skb_add_rx_frag(fixture.skb, 0, page, 32, 32, PAGE_SIZE);

	KUNIT_EXPECT_EQ(test, 16, skb_shift(target, fixture.skb, 16));
	KUNIT_EXPECT_EQ(test, 48, target->len);
	KUNIT_EXPECT_EQ(test, 48, skb_frag_size(&skb_shinfo(target)->frags[0]));
	KUNIT_EXPECT_EQ(test, 16, fixture.skb->len);
	KUNIT_EXPECT_EQ(test, 16,
			skb_frag_size(&skb_shinfo(fixture.skb)->frags[0]));
	KUNIT_EXPECT_EQ(test, 48,
			skb_frag_off(&skb_shinfo(fixture.skb)->frags[0]));

	consume_skb(target);
	consume_skb(fixture.skb);
}

static int skb_clone_fragment_worker(void *data)
{
	struct skb_clone_fragment_worker *worker = data;
	unsigned int cycle;

	for (cycle = 0; cycle < SKB_CLONE_FRAGMENT_CYCLES; cycle++) {
		struct sk_buff *clone;
		struct sk_buff *copy;
		struct sk_buff *skb;
		struct page *page;

		skb = alloc_skb(256, GFP_KERNEL);
		if (!skb)
			goto error;
		skb_put_zero(skb, 48);
		page = alloc_page(GFP_KERNEL);
		if (!page) {
			consume_skb(skb);
			goto error;
		}
		skb_add_rx_frag(skb, 0, page, 0, 64, PAGE_SIZE);

		copy = pskb_copy(skb, GFP_KERNEL);
		if (!copy) {
			consume_skb(skb);
			goto error;
		}
		consume_skb(copy);

		clone = skb_clone(skb, GFP_KERNEL);
		if (!clone) {
			consume_skb(skb);
			goto error;
		}
		if (pskb_expand_head(clone, 32, 0, GFP_KERNEL)) {
			consume_skb(clone);
			consume_skb(skb);
			goto error;
		}
		consume_skb(clone);
		consume_skb(skb);
	}
	complete(&worker->done);
	return 0;

error:
	atomic_inc(&worker->errors);
	complete(&worker->done);
	return 0;
}

static void skb_clone_fragment_test_concurrent(struct kunit *test)
{
	struct skb_clone_fragment_worker workers[SKB_CLONE_FRAGMENT_WORKERS];
	struct task_struct *tasks[SKB_CLONE_FRAGMENT_WORKERS];
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		tasks[index] = kthread_run(skb_clone_fragment_worker,
					   &workers[index], "skb-clone-frag-%u",
					   index);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
						&workers[index].done,
						SKB_CLONE_FRAGMENT_TIMEOUT));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
}

#if defined(CONFIG_RUST_SKB_CLONE_FRAGMENT) && \
	defined(CONFIG_SKB_CLONE_FRAGMENT_KUNIT_TEST)
static void skb_clone_fragment_test_failure_fixture(struct kunit *test,
						    unsigned int stage)
{
	struct skb_clone_fragment_fixture fixture;
	struct sk_buff *clone;
	struct sk_buff *output;
	struct sk_buff *target;

	if (stage <= RUST_SKB_CLONE_TEST_COPY_PUBLISH) {
		skb_clone_fragment_fixture_alloc(test, &fixture, 48, 64, 32,
						 true);
		output = pskb_copy_for_clone(fixture.skb, GFP_KERNEL);
		if (output)
			consume_skb(output);
		consume_skb(fixture.skb);
		return;
	}

	if (stage <= RUST_SKB_EXPAND_TEST_TRUESIZE) {
		skb_clone_fragment_fixture_alloc(test, &fixture, 32, 64, 32,
						 true);
		clone = skb_clone(fixture.skb, GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, clone);
		pskb_expand_head(clone, 32, 16, GFP_KERNEL);
		consume_skb(clone);
		consume_skb(fixture.skb);
		return;
	}

	if (stage <= RUST_SKB_COPY_EXPAND_TEST_ROLLBACK) {
		skb_clone_fragment_fixture_alloc(test, &fixture, 64, 64, 32,
						 false);
		output = skb_copy_expand(fixture.skb, 96, 16, GFP_KERNEL);
		if (output)
			consume_skb(output);
		consume_skb(fixture.skb);
		return;
	}

	skb_clone_fragment_fixture_alloc(test, &fixture, 128, 64, 64, false);
	if (stage <= RUST_SKB_SPLIT_TEST_HEADER_PUBLISH) {
		output = alloc_skb(256, GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, output);
		skb_split(fixture.skb, output, 96);
		consume_skb(output);
		consume_skb(fixture.skb);
		return;
	}
	if (stage <= RUST_SKB_SPLIT_TEST_PUBLISH) {
		output = alloc_skb(256, GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, output);
		skb_split(fixture.skb, output, 160);
		consume_skb(output);
		consume_skb(fixture.skb);
		return;
	}

	consume_skb(fixture.skb);
	skb_clone_fragment_fixture_alloc(test, &fixture, 0, 64, 32, false);
	if (stage == RUST_SKB_SHIFT_TEST_PARTIAL_UNCLONE ||
	    stage == RUST_SKB_SHIFT_TEST_PARTIAL_ADJUST) {
		struct page *page;

		consume_skb(fixture.skb);
		fixture.skb = alloc_skb(256, GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, fixture.skb);
		target = alloc_skb(256, GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, target);
		page = alloc_page(GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, page);
		get_page(page);
		skb_add_rx_frag(target, 0, page, 0, 32, PAGE_SIZE);
		skb_add_rx_frag(fixture.skb, 0, page, 32, 32, PAGE_SIZE);
		skb_shift(target, fixture.skb, 16);
	} else if (stage == RUST_SKB_SHIFT_TEST_MERGE) {
		struct page *page;
		struct page *second;

		consume_skb(fixture.skb);
		fixture.skb = alloc_skb(256, GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, fixture.skb);
		target = alloc_skb(256, GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, target);
		page = alloc_page(GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, page);
		second = alloc_page(GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, second);
		get_page(page);
		skb_add_rx_frag(target, 0, page, 0, 32, PAGE_SIZE);
		skb_add_rx_frag(fixture.skb, 0, page, 32, 32, PAGE_SIZE);
		skb_add_rx_frag(fixture.skb, 1, second, 0, 32, PAGE_SIZE);
		skb_shift(target, fixture.skb, 40);
	} else {
		target = alloc_skb(256, GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, target);
		skb_shift(target, fixture.skb,
			  stage == RUST_SKB_SHIFT_TEST_PARTIAL_FRAG ?
				  32 :
				  fixture.skb->len);
	}
	consume_skb(target);
	consume_skb(fixture.skb);
}

static void skb_clone_fragment_test_failure_injection(struct kunit *test)
{
	unsigned int stage;

	for (stage = 0; stage < RUST_SKB_SHIFT_TEST_STAGE_COUNT; stage++) {
		rust_skb_clone_fragment_test_reset();
		rust_skb_clone_fragment_test_fail_next(stage);
		skb_clone_fragment_test_failure_fixture(test, stage);
		KUNIT_EXPECT_GT_MSG(test,
				    rust_skb_clone_fragment_test_count(stage),
				    0, "stage=%u was not reached", stage);
		KUNIT_EXPECT_EQ_MSG(
			test, 1, rust_skb_clone_fragment_test_failure_count(),
			"stage=%u", stage);
		rust_skb_clone_fragment_test_reset();
	}
}
#endif

static struct kunit_case skb_clone_fragment_test_cases[] = {
	KUNIT_CASE(skb_clone_fragment_test_private_copy),
	KUNIT_CASE(skb_clone_fragment_test_expand_head),
	KUNIT_CASE(skb_clone_fragment_test_unclone_keep),
	KUNIT_CASE(skb_clone_fragment_test_copy_expand),
	KUNIT_CASE(skb_clone_fragment_test_split_header),
	KUNIT_CASE(skb_clone_fragment_test_split_paged),
	KUNIT_CASE(skb_clone_fragment_test_shift_full),
	KUNIT_CASE(skb_clone_fragment_test_shift_partial),
	KUNIT_CASE(skb_clone_fragment_test_shift_merge),
	KUNIT_CASE(skb_clone_fragment_test_concurrent),
#if defined(CONFIG_RUST_SKB_CLONE_FRAGMENT) && \
	defined(CONFIG_SKB_CLONE_FRAGMENT_KUNIT_TEST)
	KUNIT_CASE(skb_clone_fragment_test_failure_injection),
#endif
	{}
};

static struct kunit_suite skb_clone_fragment_test_suite = {
	.name = "skb_clone_fragment",
	.test_cases = skb_clone_fragment_test_cases,
};

kunit_test_suite(skb_clone_fragment_test_suite);

MODULE_DESCRIPTION("KUnit tests for skb clone and fragment state");
MODULE_LICENSE("GPL");
