// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/gso-segment-state-rust.h>
#include <linux/if_ether.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/netdevice.h>
#include <linux/skbuff.h>
#include <net/gso.h>

#define GSO_TEST_TYPE 0x88b5
#define GSO_TEST_HDR_LEN 8
#define GSO_TEST_MAC_LEN 14
#define GSO_TEST_HDR_SIZE 16
#define GSO_TEST_PACKET_LEN 1000
#define GSO_TEST_WORKERS 4
#define GSO_TEST_ROUNDS 64

static const u8 gso_test_hdr[GSO_TEST_HDR_SIZE] = {
	0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80,
	0x90, 0xa0, 0xb0, 0xc0, 0xd0, 0xe0, 0xf0, 0x00,
};

static struct sk_buff *gso_test_segment(struct sk_buff *skb,
					netdev_features_t features)
{
	return skb_segment(skb, features);
}

static struct packet_offload gso_test_offload = {
	.type = htons(GSO_TEST_TYPE),
	.priority = 0,
	.callbacks = {
		.gso_segment = gso_test_segment,
	},
};

static void gso_test_remove_offload(void *data)
{
	dev_remove_offload(data);
}

static void gso_test_add_offload(struct kunit *test)
{
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action_or_reset(test, gso_test_remove_offload,
						  &gso_test_offload));
	dev_add_offload(&gso_test_offload);
}

static struct sk_buff *
gso_test_alloc_packet(struct kunit *test, unsigned int header_len,
		      unsigned int payload_len, __be16 protocol,
		      unsigned int gso_size, unsigned int gso_type)
{
	struct skb_shared_info *shinfo;
	struct sk_buff *skb;
	void *data;

	KUNIT_ASSERT_LE(test, header_len, GSO_TEST_HDR_SIZE);
	skb = alloc_skb(header_len + payload_len + 256, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	skb_reserve(skb, 64);

	skb_reset_mac_header(skb);
	data = skb_put(skb, header_len + payload_len);
	memset(data, 0x5a, header_len + payload_len);
	if (header_len)
		memcpy(data, gso_test_hdr, header_len);
	skb_pull(skb, header_len);
	skb_reset_network_header(skb);
	skb_reset_transport_header(skb);
	skb_reset_mac_len(skb);

	skb->protocol = protocol;
	skb->ip_summed = CHECKSUM_PARTIAL;
	shinfo = skb_shinfo(skb);
	shinfo->gso_size = gso_size;
	shinfo->gso_type = gso_type;
	return skb;
}

static void gso_test_add_fragment(struct kunit *test, struct sk_buff *skb,
				  unsigned int len)
{
	struct page *page;
	unsigned int index = skb_shinfo(skb)->nr_frags;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	skb_fill_page_desc(skb, index, page, 0, len);
	skb->data_len += len;
	skb->len += len;
	skb->truesize += len;
}

static struct sk_buff *gso_test_alloc_frag_packet(struct kunit *test,
						  unsigned int payload_len)
{
	struct sk_buff *skb;

	skb = alloc_skb(GSO_TEST_MAC_LEN + payload_len + 256, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	skb_reserve(skb, GSO_TEST_MAC_LEN);
	__skb_put(skb, GSO_TEST_MAC_LEN + payload_len);
	skb_pull(skb, GSO_TEST_MAC_LEN);
	skb_reset_network_header(skb);
	skb_reset_transport_header(skb);
	return skb;
}

static void gso_test_free_result(struct kunit *test, struct sk_buff *segs)
{
	struct sk_buff *cur, *next;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(segs));
	for (cur = segs; cur; cur = next) {
		next = cur->next;
		consume_skb(cur);
	}
}

static void gso_test_validate_len(struct kunit *test)
{
	struct skb_shared_info *shinfo;
	struct sk_buff *skb;
	struct sk_buff *first, *second;

	skb = gso_test_alloc_packet(test, GSO_TEST_HDR_LEN, GSO_TEST_PACKET_LEN,
				    htons(GSO_TEST_TYPE), GSO_TEST_PACKET_LEN,
				    SKB_GSO_TCPV4);
	*(u8 *)skb->data = 5 << 4;

	KUNIT_EXPECT_TRUE(test, skb_gso_validate_network_len(
					skb, GSO_TEST_PACKET_LEN + 20));
	KUNIT_EXPECT_FALSE(test, skb_gso_validate_network_len(
					 skb, GSO_TEST_PACKET_LEN + 19));
	KUNIT_EXPECT_TRUE(test, skb_gso_validate_mac_len(
					skb, GSO_TEST_HDR_LEN +
						     GSO_TEST_PACKET_LEN + 20));
	KUNIT_EXPECT_FALSE(
		test,
		skb_gso_validate_mac_len(
			skb, GSO_TEST_HDR_LEN + GSO_TEST_PACKET_LEN + 19));

	first = gso_test_alloc_frag_packet(test, 100);
	second = gso_test_alloc_frag_packet(test, 200);
	first->next = second;
	shinfo = skb_shinfo(skb);
	shinfo->gso_size = GSO_BY_FRAGS;
	shinfo->frag_list = first;
	skb->len += first->len + second->len;
	skb->data_len += first->len + second->len;
	skb->truesize += first->truesize + second->truesize;

	KUNIT_EXPECT_TRUE(test, skb_gso_validate_network_len(skb, 220));
	KUNIT_EXPECT_FALSE(test, skb_gso_validate_network_len(skb, 219));
	KUNIT_EXPECT_TRUE(test, skb_gso_validate_mac_len(skb, 228));
	KUNIT_EXPECT_FALSE(test, skb_gso_validate_mac_len(skb, 227));
	consume_skb(skb);
}

static void gso_test_dispatch(struct kunit *test)
{
	netdev_features_t features = NETIF_F_SG | NETIF_F_HW_CSUM;
	struct sk_buff *skb, *segs, *cur, *next;
	unsigned int count;

	gso_test_add_offload(test);

	skb = gso_test_alloc_packet(test, 0, 250, htons(GSO_TEST_TYPE), 100, 0);
	segs = skb_eth_gso_segment(skb, features, htons(GSO_TEST_TYPE));
	for (cur = segs, count = 0; cur; cur = next, count++)
		next = cur->next;
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(segs));
	KUNIT_EXPECT_EQ(test, 3U, count);
	gso_test_free_result(test, segs);
	consume_skb(skb);

	skb = gso_test_alloc_packet(test, 0, 250, htons(GSO_TEST_TYPE), 100, 0);
	skb_reset_mac_header(skb);
	skb->mac_len = 0;
	segs = skb_mac_gso_segment(skb, features);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(segs));
	gso_test_free_result(test, segs);
	consume_skb(skb);

	skb = gso_test_alloc_packet(test, 0, 250, htons(GSO_TEST_TYPE), 100, 0);
	segs = __skb_gso_segment(skb, features, true);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(segs));
	for (cur = segs, count = 0; cur; cur = next, count++)
		next = cur->next;
	KUNIT_EXPECT_EQ(test, 3U, count);
	gso_test_free_result(test, segs);
	consume_skb(skb);
}

static void gso_test_segment_list_case(struct kunit *test)
{
	netdev_features_t features = NETIF_F_SG | NETIF_F_HW_CSUM |
				     NETIF_F_FRAGLIST;
	struct sk_buff *parent, *first, *second, *segs, *cur;
	unsigned int count = 0;

	parent = gso_test_alloc_packet(test, GSO_TEST_MAC_LEN, 100,
				       htons(GSO_TEST_TYPE), 0,
				       SKB_GSO_FRAGLIST);
	SKB_GSO_CB(parent)->mac_offset = skb_mac_header(parent) - parent->head;
	first = gso_test_alloc_frag_packet(test, 100);
	second = gso_test_alloc_frag_packet(test, 100);
	first->next = second;
	skb_shinfo(parent)->frag_list = first;
	parent->len += first->len + second->len;
	parent->data_len += first->len + second->len;
	parent->truesize += first->truesize + second->truesize;

	segs = skb_segment_list(parent, features, GSO_TEST_MAC_LEN);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(segs));
	KUNIT_EXPECT_PTR_EQ(test, parent, segs);
	for (cur = segs; cur; cur = cur->next, count++) {
		KUNIT_EXPECT_EQ(test, GSO_TEST_MAC_LEN + 100, cur->len);
		KUNIT_EXPECT_PTR_EQ(test, skb_mac_header(cur), cur->data);
		KUNIT_EXPECT_EQ(test, 0,
				memcmp(cur->data, gso_test_hdr,
				       GSO_TEST_MAC_LEN));
	}
	KUNIT_EXPECT_EQ(test, 3U, count);
	kfree_skb_list(segs);
	consume_skb(parent);
}

static void gso_test_partial(struct kunit *test)
{
	netdev_features_t features = NETIF_F_SG | NETIF_F_HW_CSUM |
				     NETIF_F_GSO_PARTIAL;
	struct sk_buff *skb, *segs, *cur, *next;
	struct sk_buff *tail = NULL;
	unsigned int lengths[2];
	unsigned int count = 0;

	skb = gso_test_alloc_packet(test, 0, 100, htons(ETH_P_IP), 100,
				    SKB_GSO_TCPV4);
	*(u8 *)skb->data = 5 << 4;
	gso_test_add_fragment(test, skb, 100);
	gso_test_add_fragment(test, skb, 3);

	segs = skb_segment(skb, features);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(segs));
	for (cur = segs; cur; cur = next, count++) {
		next = cur->next;
		if (count < ARRAY_SIZE(lengths))
			lengths[count] = cur->len;
		tail = cur;
	}
	KUNIT_ASSERT_EQ(test, 2U, count);
	KUNIT_EXPECT_EQ(test, 200U, lengths[0]);
	KUNIT_EXPECT_EQ(test, 3U, lengths[1]);
	KUNIT_EXPECT_PTR_EQ(test, tail, segs->prev);
	gso_test_free_result(test, segs);
	consume_skb(skb);
}

struct gso_test_worker {
	atomic_t errors;
	atomic_t iterations;
	struct completion done;
};

static struct sk_buff *gso_test_make_worker_packet(void)
{
	struct sk_buff *skb;

	skb = alloc_skb(512, GFP_KERNEL);
	if (!skb)
		return NULL;
	skb_reserve(skb, 64);
	skb_reset_mac_header(skb);
	if (!skb_put(skb, 250))
		goto fail;
	skb_reset_network_header(skb);
	skb_reset_transport_header(skb);
	skb_reset_mac_len(skb);
	skb->protocol = htons(GSO_TEST_TYPE);
	skb->ip_summed = CHECKSUM_PARTIAL;
	skb_shinfo(skb)->gso_size = 100;
	return skb;

fail:
	consume_skb(skb);
	return NULL;
}

static int gso_test_worker(void *data)
{
	struct gso_test_worker *worker = data;
	netdev_features_t features = NETIF_F_SG | NETIF_F_HW_CSUM;
	unsigned int i;

	for (i = 0; i < GSO_TEST_ROUNDS; i++) {
		struct sk_buff *skb = gso_test_make_worker_packet();
		struct sk_buff *segs;
		struct sk_buff *cur, *next;
		unsigned int count = 0;

		if (!skb) {
			atomic_inc(&worker->errors);
			break;
		}
		segs = skb_segment(skb, features);
		if (IS_ERR_OR_NULL(segs)) {
			atomic_inc(&worker->errors);
			consume_skb(skb);
			break;
		}
		for (cur = segs; cur; cur = next, count++)
			next = cur->next;
		if (count != 3)
			atomic_inc(&worker->errors);
		kfree_skb_list(segs);
		consume_skb(skb);
		atomic_inc(&worker->iterations);
	}
	complete(&worker->done);
	return 0;
}

static void gso_test_concurrent(struct kunit *test)
{
	struct gso_test_worker workers[GSO_TEST_WORKERS] = {};
	struct task_struct *tasks[GSO_TEST_WORKERS] = {};
	unsigned long timeout;
	bool timed_out = false;
	unsigned int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	timeout = msecs_to_jiffies(5000);
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		atomic_set(&workers[index].errors, 0);
		atomic_set(&workers[index].iterations, 0);
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(gso_test_worker, &workers[index],
					   "gso-state-worker-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++)
		if (!wait_for_completion_timeout(&workers[index].done, timeout))
			timed_out = true;
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
		KUNIT_EXPECT_EQ(test, GSO_TEST_ROUNDS,
				atomic_read(&workers[index].iterations));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_GSO_SEGMENT_STATE
static void gso_test_capture_init(void)
{
	rust_gso_segment_test_reset();
	rust_gso_segment_test_scope(true);
	rust_gso_segment_test_capture(true);
}

static struct sk_buff *gso_test_failure_packet(struct kunit *test)
{
	struct sk_buff *skb;

	skb = gso_test_alloc_packet(test, GSO_TEST_HDR_LEN, GSO_TEST_PACKET_LEN,
				    htons(GSO_TEST_TYPE), GSO_TEST_PACKET_LEN,
				    SKB_GSO_TCPV4);
	*(u8 *)skb->data = 5 << 4;
	return skb;
}

static void gso_test_failure_recovery(struct kunit *test)
{
	netdev_features_t features = NETIF_F_SG | NETIF_F_HW_CSUM;
	struct sk_buff *skb, *segs;
	unsigned int failures = 0;

	gso_test_capture_init();
	gso_test_add_offload(test);

	skb = gso_test_failure_packet(test);
	rust_gso_segment_test_fail_next(RUST_GSO_TEST_ENTRY_NETWORK_LEN,
					RUST_GSO_TEST_POINT_ENTRY);
	KUNIT_EXPECT_FALSE(test, skb_gso_validate_network_len(
					 skb, GSO_TEST_PACKET_LEN + 20));
	failures++;
	KUNIT_EXPECT_TRUE(test, skb_gso_validate_network_len(
					skb, GSO_TEST_PACKET_LEN + 20));

	rust_gso_segment_test_fail_next(RUST_GSO_TEST_ENTRY_MAC_LEN,
					RUST_GSO_TEST_POINT_ENTRY);
	KUNIT_EXPECT_FALSE(test, skb_gso_validate_mac_len(skb, 2048));
	failures++;
	consume_skb(skb);

	skb = gso_test_alloc_packet(test, 0, 250, htons(GSO_TEST_TYPE), 100, 0);
	rust_gso_segment_test_fail_next(RUST_GSO_TEST_ENTRY_ETH,
					RUST_GSO_TEST_POINT_ENTRY);
	KUNIT_EXPECT_TRUE(test, IS_ERR(skb_eth_gso_segment(
					skb, features, htons(GSO_TEST_TYPE))));
	failures++;
	segs = skb_eth_gso_segment(skb, features, htons(GSO_TEST_TYPE));
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(segs));
	gso_test_free_result(test, segs);
	consume_skb(skb);

	skb = gso_test_alloc_packet(test, 0, 250, htons(GSO_TEST_TYPE), 100, 0);
	skb_reset_mac_header(skb);
	skb->mac_len = 0;
	rust_gso_segment_test_fail_next(RUST_GSO_TEST_ENTRY_MAC,
					RUST_GSO_TEST_POINT_PLAN);
	KUNIT_EXPECT_TRUE(test, IS_ERR(skb_mac_gso_segment(skb, features)));
	failures++;
	segs = skb_mac_gso_segment(skb, features);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(segs));
	gso_test_free_result(test, segs);
	consume_skb(skb);

	skb = gso_test_alloc_packet(test, 0, 250, htons(GSO_TEST_TYPE), 100, 0);
	rust_gso_segment_test_fail_next(RUST_GSO_TEST_ENTRY_SEGMENT,
					RUST_GSO_TEST_POINT_ENTRY);
	KUNIT_EXPECT_TRUE(test, IS_ERR(__skb_gso_segment(skb, features, true)));
	failures++;
	consume_skb(skb);

	skb = gso_test_alloc_packet(test, 0, 250, htons(GSO_TEST_TYPE), 100, 0);
	rust_gso_segment_test_fail_next(RUST_GSO_TEST_ENTRY_PLAN,
					RUST_GSO_TEST_POINT_PLAN);
	KUNIT_EXPECT_TRUE(test, IS_ERR(skb_segment(skb, features)));
	failures++;
	segs = skb_segment(skb, features);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(segs));
	gso_test_free_result(test, segs);
	consume_skb(skb);

	skb = gso_test_alloc_packet(test, 0, 250, htons(GSO_TEST_TYPE), 100, 0);
	rust_gso_segment_test_fail_next(RUST_GSO_TEST_ENTRY_PLAN,
					RUST_GSO_TEST_POINT_CREATE);
	KUNIT_EXPECT_TRUE(test, IS_ERR(skb_segment(skb, features)));
	failures++;
	consume_skb(skb);

	skb = gso_test_alloc_packet(test, 14, 100, htons(GSO_TEST_TYPE), 0,
				    SKB_GSO_FRAGLIST);
	SKB_GSO_CB(skb)->mac_offset = skb_mac_header(skb) - skb->head;
	{
		struct sk_buff *child = gso_test_alloc_frag_packet(test, 100);

		skb_shinfo(skb)->frag_list = child;
		skb->len += child->len;
		skb->data_len += child->len;
		skb->truesize += child->truesize;
	}
	rust_gso_segment_test_fail_next(RUST_GSO_TEST_ENTRY_SEGMENT_LIST,
					RUST_GSO_TEST_POINT_CREATE);
	KUNIT_EXPECT_TRUE(test,
			  IS_ERR(skb_segment_list(skb,
						  NETIF_F_SG | NETIF_F_HW_CSUM |
							  NETIF_F_FRAGLIST,
						  14)));
	failures++;
	consume_skb(skb);

	KUNIT_EXPECT_EQ(test, failures, rust_gso_segment_test_failure_count());
	rust_gso_segment_test_reset();
}

static void gso_test_rust_trace(struct kunit *test)
{
	netdev_features_t features = NETIF_F_SG | NETIF_F_HW_CSUM;
	struct sk_buff *skb, *segs;

	gso_test_capture_init();
	skb = gso_test_failure_packet(test);
	KUNIT_EXPECT_TRUE(test, skb_gso_validate_network_len(
					skb, GSO_TEST_PACKET_LEN + 20));
	KUNIT_EXPECT_EQ(test, 2U, rust_gso_segment_test_trace_count());
	KUNIT_EXPECT_EQ(test, RUST_GSO_TEST_TRACE_ENTRY,
			rust_gso_segment_test_trace_at(0));
	KUNIT_EXPECT_EQ(test, RUST_GSO_TEST_TRACE_PLAN,
			rust_gso_segment_test_trace_at(1));
	KUNIT_EXPECT_EQ(
		test, 1U,
		rust_gso_segment_test_count(RUST_GSO_TEST_ENTRY_NETWORK_LEN,
					    RUST_GSO_TEST_STAGE_COMPLETE));
	consume_skb(skb);

	gso_test_capture_init();
	skb = gso_test_alloc_packet(test, 0, 250, htons(GSO_TEST_TYPE), 100, 0);
	segs = skb_segment(skb, features);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(segs));
	KUNIT_EXPECT_EQ(test, 4U, rust_gso_segment_test_trace_count());
	KUNIT_EXPECT_EQ(test, RUST_GSO_TEST_TRACE_ENTRY,
			rust_gso_segment_test_trace_at(0));
	KUNIT_EXPECT_EQ(test, RUST_GSO_TEST_TRACE_PLAN,
			rust_gso_segment_test_trace_at(1));
	KUNIT_EXPECT_EQ(test, RUST_GSO_TEST_TRACE_CREATE,
			rust_gso_segment_test_trace_at(2));
	KUNIT_EXPECT_EQ(test, RUST_GSO_TEST_TRACE_COMMIT,
			rust_gso_segment_test_trace_at(3));
	KUNIT_EXPECT_EQ(
		test, 1U,
		rust_gso_segment_test_count(RUST_GSO_TEST_ENTRY_PLAN,
					    RUST_GSO_TEST_STAGE_COMPLETE));
	gso_test_free_result(test, segs);
	consume_skb(skb);
	rust_gso_segment_test_reset();
}
#endif

static struct kunit_case gso_segment_test_cases[] = {
	KUNIT_CASE(gso_test_validate_len),
	KUNIT_CASE(gso_test_dispatch),
	KUNIT_CASE(gso_test_segment_list_case),
	KUNIT_CASE(gso_test_partial),
	KUNIT_CASE(gso_test_concurrent),
#ifdef CONFIG_RUST_GSO_SEGMENT_STATE
	KUNIT_CASE(gso_test_failure_recovery),
	KUNIT_CASE(gso_test_rust_trace),
#endif
	{}
};

static struct kunit_suite gso_segment_test_suite = {
	.name = "gso_segment_state",
	.test_cases = gso_segment_test_cases,
};

kunit_test_suite(gso_segment_test_suite);

MODULE_DESCRIPTION("KUnit tests for GSO segment state");
MODULE_LICENSE("GPL");
