// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/gro-aggregate-state-rust.h>
#include <linux/if_ether.h>
#include <linux/kthread.h>
#include <linux/netdevice.h>
#include <linux/skbuff.h>
#include <net/gro.h>

#define GRO_TEST_TYPE 0x88b5
#define GRO_TEST_MERGE_MARK 0x4d455247
#define GRO_TEST_WORKERS 4
#define GRO_TEST_ROUNDS 64
#define GRO_TEST_PACKET_LEN 64

static atomic_t gro_test_completions;

static struct sk_buff *gro_test_gro_receive(struct list_head *head,
					    struct sk_buff *skb)
{
	struct sk_buff *p;
	int ret;

	if (skb->mark != GRO_TEST_MERGE_MARK) {
		NAPI_GRO_CB(skb)->same_flow = 0;
		return NULL;
	}

	p = list_first_entry_or_null(head, struct sk_buff, list);
	if (!p || !NAPI_GRO_CB(p)->same_flow) {
		NAPI_GRO_CB(skb)->same_flow = 0;
		return NULL;
	}

	ret = skb_gro_receive(p, skb);
	if (ret) {
		NAPI_GRO_CB(skb)->flush = 1;
		NAPI_GRO_CB(skb)->same_flow = 0;
	}
	return NULL;
}

static int gro_test_gro_complete(struct sk_buff *skb, int nhoff)
{
	atomic_inc(&gro_test_completions);
	return 0;
}

static struct packet_offload gro_test_offload = {
	.type = htons(GRO_TEST_TYPE),
	.priority = 0,
	.callbacks = {
		.gro_receive = gro_test_gro_receive,
		.gro_complete = gro_test_gro_complete,
	},
};

static void gro_test_remove_offload(void *data)
{
	dev_remove_offload(data);
}

static void gro_test_add_offload(struct kunit *test)
{
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action_or_reset(test, gro_test_remove_offload,
						  &gro_test_offload));
	dev_add_offload(&gro_test_offload);
}

static void gro_test_setup_netdev(struct net_device *dev)
{
	ether_setup(dev);
	dev->features |= NETIF_F_GRO;
}

static void gro_test_free_netdev(void *data)
{
	free_netdev(data);
}

static struct net_device *gro_test_alloc_netdev(struct kunit *test)
{
	struct net_device *dev;

	dev = alloc_netdev(0, "gro%d", NET_NAME_UNKNOWN, gro_test_setup_netdev);
	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action_or_reset(test, gro_test_free_netdev,
						  dev));
	return dev;
}

static void gro_test_init_merge_source(struct sk_buff *p)
{
	NAPI_GRO_CB(p)->last = p;
	NAPI_GRO_CB(p)->count = 1;
	skb_shinfo(p)->gso_size = GRO_TEST_PACKET_LEN;
}

static struct sk_buff *gro_test_alloc_packet(struct kunit *test,
					     struct net_device *dev,
					     unsigned int len,
					     unsigned int mark)
{
	struct sk_buff *skb;
	void *data;

	skb = alloc_skb(256, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	skb_reserve(skb, NET_SKB_PAD);
	data = skb_put(skb, len);
	memset(data, 0, len);
	skb_reset_mac_header(skb);
	skb->dev = dev;
	skb->protocol = htons(GRO_TEST_TYPE);
	skb->mark = mark;
	return skb;
}

static struct sk_buff *gro_test_alloc_eth_packet(struct kunit *test,
						 struct net_device *dev)
{
	struct sk_buff *skb;
	struct ethhdr *eth;

	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	eth = (struct ethhdr *)skb->data;
	eth->h_proto = htons(GRO_TEST_TYPE);
	skb->protocol = 0;
	return skb;
}

static void gro_test_init_node(struct kunit *test, struct gro_node *gro)
{
	memset(gro, 0xa5, sizeof(*gro));
	gro_init(gro);
	KUNIT_EXPECT_EQ(test, 0UL, gro->bitmask);
	KUNIT_EXPECT_EQ(test, 0U, gro->cached_napi_id);
	KUNIT_EXPECT_EQ(test, 0U, gro->rx_count);
	KUNIT_EXPECT_TRUE(test, list_empty(&gro->rx_list));
	for (unsigned int index = 0; index < GRO_HASH_BUCKETS; index++) {
		KUNIT_EXPECT_EQ(test, 0, gro->hash[index].count);
		KUNIT_EXPECT_TRUE(test, list_empty(&gro->hash[index].list));
	}
}

static void gro_test_init_and_cleanup(struct kunit *test)
{
	struct net_device *dev = gro_test_alloc_netdev(test);
	struct gro_node gro;
	struct sk_buff *skb;

	gro_test_init_node(test, &gro);

	for (unsigned int index = 0; index < 2; index++) {
		skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
		list_add(&skb->list, &gro.hash[3].list);
		gro.hash[3].count++;
	}
	gro.bitmask |= BIT(3);
	gro.cached_napi_id = 7;

	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	list_add_tail(&skb->list, &gro.rx_list);
	gro.rx_count = 1;

	gro_cleanup(&gro);
	KUNIT_EXPECT_EQ(test, 0UL, gro.bitmask);
	KUNIT_EXPECT_EQ(test, 0U, gro.cached_napi_id);
	KUNIT_EXPECT_EQ(test, 0U, gro.rx_count);
	for (unsigned int index = 0; index < GRO_HASH_BUCKETS; index++)
		KUNIT_EXPECT_EQ(test, 0, gro.hash[index].count);

	gro_init(&gro);
	gro_cleanup(&gro);
}

static void gro_test_merge_and_list(struct kunit *test)
{
	struct net_device *dev = gro_test_alloc_netdev(test);
	struct sk_buff *p, *skb;
	int ret;

	p = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	gro_test_init_merge_source(p);
	NAPI_GRO_CB(skb)->data_offset = 0;
	NAPI_GRO_CB(skb)->count = 1;
	NAPI_GRO_CB(skb)->flush = 0;

	ret = skb_gro_receive(p, skb);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 2U, NAPI_GRO_CB(p)->count);
	KUNIT_EXPECT_EQ(test, 128U, p->len);
	KUNIT_EXPECT_PTR_EQ(test, skb, skb_shinfo(p)->frag_list);
	KUNIT_EXPECT_EQ(test, 1U, (unsigned int)NAPI_GRO_CB(skb)->same_flow);
	kfree_skb(p);

	p = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	gro_test_init_merge_source(p);
	NAPI_GRO_CB(skb)->data_offset = 0;
	NAPI_GRO_CB(skb)->count = 1;
	NAPI_GRO_CB(skb)->flush = 0;

	ret = skb_gro_receive_list(p, skb);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 2U, NAPI_GRO_CB(p)->count);
	KUNIT_EXPECT_EQ(test, 128U, p->len);
	KUNIT_EXPECT_PTR_EQ(test, skb, skb_shinfo(p)->frag_list);
	KUNIT_EXPECT_EQ(test, 1U, (unsigned int)NAPI_GRO_CB(skb)->same_flow);
	kfree_skb(p);

	p = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	gro_test_init_merge_source(p);
	NAPI_GRO_CB(skb)->data_offset = 0;
	NAPI_GRO_CB(skb)->count = 1;
	NAPI_GRO_CB(skb)->flush = 0;
	p->pp_recycle = 1;
	ret = skb_gro_receive(p, skb);
	KUNIT_EXPECT_EQ(test, -ETOOMANYREFS, ret);
	p->pp_recycle = 0;
	kfree_skb(skb);
	kfree_skb(p);

	p = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	gro_test_init_merge_source(p);
	NAPI_GRO_CB(skb)->data_offset = 0;
	NAPI_GRO_CB(skb)->count = 1;
	NAPI_GRO_CB(skb)->flush = 1;
	ret = skb_gro_receive(p, skb);
	KUNIT_EXPECT_EQ(test, -E2BIG, ret);
	kfree_skb(skb);
	kfree_skb(p);

	p = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	skb = gro_test_alloc_packet(test, dev, 8, 0);
	NAPI_GRO_CB(skb)->data_offset = 16;
	NAPI_GRO_CB(skb)->flush = 0;
	ret = skb_gro_receive_list(p, skb);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1U, NAPI_GRO_CB(skb)->flush);
	kfree_skb(skb);
	kfree_skb(p);
}

static void gro_test_receive_and_flush(struct kunit *test)
{
	struct net_device *dev = gro_test_alloc_netdev(test);
	struct gro_node gro;
	struct sk_buff *skb, *held;
	gro_result_t ret;

	gro_test_add_offload(test);
	atomic_set(&gro_test_completions, 0);
	gro_test_init_node(test, &gro);

	rcu_read_lock();
	KUNIT_EXPECT_PTR_EQ(test, &gro_test_offload,
			    gro_find_receive_by_type(htons(GRO_TEST_TYPE)));
	KUNIT_EXPECT_PTR_EQ(test, &gro_test_offload,
			    gro_find_complete_by_type(htons(GRO_TEST_TYPE)));
	KUNIT_EXPECT_NULL(test,
			  gro_find_receive_by_type(htons(GRO_TEST_TYPE + 1)));
	rcu_read_unlock();

	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	ret = gro_receive_skb(&gro, skb);
	KUNIT_EXPECT_EQ(test, GRO_HELD, ret);
	KUNIT_EXPECT_EQ(test, 1, gro.hash[0].count);
	KUNIT_EXPECT_TRUE(test, gro.bitmask & BIT(0));
	held = list_first_entry(&gro.hash[0].list, struct sk_buff, list);
	KUNIT_EXPECT_PTR_EQ(test, skb, held);

	__gro_flush(&gro, true);
	KUNIT_EXPECT_EQ(test, 1, gro.hash[0].count);
	KUNIT_EXPECT_TRUE(test, gro.bitmask & BIT(0));

	__gro_flush(&gro, false);
	KUNIT_EXPECT_EQ(test, 0, gro.hash[0].count);
	KUNIT_EXPECT_FALSE(test, gro.bitmask & BIT(0));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&gro_test_completions));
	gro_normal_list(&gro);
	KUNIT_EXPECT_EQ(test, 0U, gro.rx_count);
	gro_cleanup(&gro);

	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN,
				    GRO_TEST_MERGE_MARK);
	ret = gro_receive_skb(&gro, skb);
	KUNIT_EXPECT_EQ(test, GRO_HELD, ret);

	held = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN,
				     GRO_TEST_MERGE_MARK);
	ret = gro_receive_skb(&gro, held);
	KUNIT_EXPECT_EQ(test, GRO_MERGED, ret);
	KUNIT_EXPECT_EQ(test, 2U, NAPI_GRO_CB(skb)->count);
	KUNIT_EXPECT_EQ(test, 128U, skb->len);
	KUNIT_EXPECT_EQ(test, 1, gro.hash[0].count);
	KUNIT_EXPECT_PTR_EQ(test, held, skb_shinfo(skb)->frag_list);

	gro_flush_normal(&gro, false);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&gro_test_completions));
	KUNIT_EXPECT_EQ(test, 0, gro.hash[0].count);
	KUNIT_EXPECT_FALSE(test, gro.bitmask & BIT(0));
	gro_cleanup(&gro);
}

static void gro_test_frag_receive(struct kunit *test)
{
	struct net_device *dev = gro_test_alloc_netdev(test);
	struct napi_struct napi = {};
	struct sk_buff *skb, *held;
	gro_result_t ret;

	gro_test_add_offload(test);
	napi.dev = dev;
	gro_test_init_node(test, &napi.gro);

	skb = gro_test_alloc_eth_packet(test, dev);
	napi.skb = skb;
	ret = napi_gro_frags(&napi);
	KUNIT_EXPECT_EQ(test, GRO_HELD, ret);
	KUNIT_EXPECT_NULL(test, napi.skb);
	KUNIT_EXPECT_EQ(test, 1, napi.gro.hash[0].count);
	held = list_first_entry(&napi.gro.hash[0].list, struct sk_buff, list);
	KUNIT_EXPECT_PTR_EQ(test, skb, held);
	KUNIT_EXPECT_EQ(test, htons(GRO_TEST_TYPE), skb->protocol);

	gro_flush_normal(&napi.gro, false);
	KUNIT_EXPECT_EQ(test, 0, napi.gro.hash[0].count);
	gro_cleanup(&napi.gro);
}

struct gro_test_worker_context {
	struct net_device *dev;
	struct completion started;
	struct completion done;
	atomic_t stop;
	atomic_t iterations;
	atomic_t errors;
};

static int gro_test_worker(void *data)
{
	struct gro_test_worker_context *context = data;
	struct gro_node gro;
	unsigned int count = 0;

	gro_init(&gro);
	complete(&context->started);

	while (!atomic_read(&context->stop)) {
		struct sk_buff *skb;
		gro_result_t ret;

		skb = alloc_skb(256, GFP_KERNEL);
		if (!skb) {
			atomic_inc(&context->errors);
			break;
		}
		skb_reserve(skb, NET_SKB_PAD);
		memset(skb_put(skb, GRO_TEST_PACKET_LEN), 0,
		       GRO_TEST_PACKET_LEN);
		skb_reset_mac_header(skb);
		skb->dev = context->dev;
		skb->protocol = htons(GRO_TEST_TYPE);

		ret = gro_receive_skb(&gro, skb);
		if (ret != GRO_HELD)
			atomic_inc(&context->errors);
		else
			gro_flush_normal(&gro, false);

		count++;
		atomic_set(&context->iterations, count);
		if (!(count & 31))
			cond_resched();
	}

	gro_cleanup(&gro);
	complete(&context->done);
	return 0;
}

static void gro_test_concurrent(struct kunit *test)
{
	struct gro_test_worker_context contexts[GRO_TEST_WORKERS] = {};
	struct task_struct *tasks[GRO_TEST_WORKERS] = {};
	struct net_device *dev = gro_test_alloc_netdev(test);
	unsigned long deadline;
	unsigned long timeout;
	bool timed_out = false;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	gro_test_add_offload(test);
	timeout = msecs_to_jiffies(5000);
	deadline = jiffies + timeout;
	for (unsigned int index = 0; index < ARRAY_SIZE(contexts); index++) {
		contexts[index].dev = dev;
		atomic_set(&contexts[index].stop, 0);
		atomic_set(&contexts[index].iterations, 0);
		atomic_set(&contexts[index].errors, 0);
		init_completion(&contexts[index].started);
		init_completion(&contexts[index].done);
		tasks[index] = kthread_run(gro_test_worker, &contexts[index],
					   "gro-state-worker-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (unsigned int index = 0; index < ARRAY_SIZE(contexts); index++)
		if (!wait_for_completion_timeout(&contexts[index].started,
						 timeout))
			timed_out = true;

	while (true) {
		bool done = true;
		bool failed = false;

		for (unsigned int index = 0; index < ARRAY_SIZE(contexts);
		     index++) {
			done &= atomic_read(&contexts[index].iterations) >=
				GRO_TEST_ROUNDS;
			failed |= atomic_read(&contexts[index].errors) != 0;
		}
		if (done)
			break;
		if (failed) {
			timed_out = true;
			break;
		}
		if (time_after(jiffies, deadline)) {
			timed_out = true;
			break;
		}
		if (msleep_interruptible(1))
			break;
	}

	for (unsigned int index = 0; index < ARRAY_SIZE(contexts); index++)
		atomic_set(&contexts[index].stop, 1);
	for (unsigned int index = 0; index < ARRAY_SIZE(contexts); index++)
		if (!wait_for_completion_timeout(&contexts[index].done,
						 timeout))
			timed_out = true;

	for (unsigned int index = 0; index < ARRAY_SIZE(contexts); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_GE(test, atomic_read(&contexts[index].iterations),
				GRO_TEST_ROUNDS);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&contexts[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_GRO_AGGREGATE_STATE
static void gro_test_capture_init(void)
{
	rust_gro_aggregate_test_reset();
	rust_gro_aggregate_test_scope(true);
	rust_gro_aggregate_test_capture(true);
}

static void gro_test_native_reuse(struct kunit *test)
{
	struct net_device *dev = gro_test_alloc_netdev(test);
	struct napi_struct napi = {};
	struct sk_buff *skb;

	napi.dev = dev;

	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	napi_reuse_skb(&napi, skb);
	KUNIT_EXPECT_PTR_EQ(test, skb, napi.skb);
	KUNIT_EXPECT_EQ(test, 0U, skb_headlen(skb));
	KUNIT_EXPECT_PTR_EQ(test, dev, skb->dev);
	KUNIT_EXPECT_EQ(test, 0, skb->skb_iif);
	KUNIT_EXPECT_EQ(test, PACKET_HOST, (unsigned int)skb->pkt_type);
	KUNIT_EXPECT_EQ(test, CHECKSUM_NONE, (unsigned int)skb->ip_summed);
	KUNIT_EXPECT_EQ(test, 0U, skb_shinfo(skb)->gso_type);
	KUNIT_EXPECT_EQ(test, 0U, skb_shinfo(skb)->gso_size);
	KUNIT_EXPECT_EQ(test, 0ULL, skb_shinfo(skb)->hwtstamps.hwtstamp);
	napi.skb = NULL;
	kfree_skb(skb);

	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	skb->pfmemalloc = 1;
	napi_reuse_skb(&napi, skb);
	KUNIT_EXPECT_NULL(test, napi.skb);
}

static noinline_for_stack unsigned int
gro_test_failure_init_merge(struct kunit *test, struct net_device *dev,
			    struct gro_node *gro)
{
	struct sk_buff *p, *skb;
	int ret;
	unsigned int failures = 0;

	gro->rx_count = 0x1234;
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_INIT,
					  RUST_GRO_TEST_STAGE_ENTRY);
	gro_init(gro);
	KUNIT_EXPECT_EQ(test, 0x1234U, gro->rx_count);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_INIT,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	gro_init(gro);
	KUNIT_EXPECT_EQ(test, 0x1234U, gro->rx_count);
	failures += 2;
	gro_init(gro);

	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	list_add(&skb->list, &gro->hash[0].list);
	gro->hash[0].count = 1;
	gro->bitmask = BIT(0);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_CLEANUP,
					  RUST_GRO_TEST_STAGE_ENTRY);
	gro_cleanup(gro);
	KUNIT_EXPECT_EQ(test, 1, gro->hash[0].count);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_CLEANUP,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	gro_cleanup(gro);
	KUNIT_EXPECT_EQ(test, 1, gro->hash[0].count);
	failures += 2;
	gro_cleanup(gro);
	gro_init(gro);

	p = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	gro_test_init_merge_source(p);
	NAPI_GRO_CB(skb)->data_offset = 0;
	NAPI_GRO_CB(skb)->count = 1;
	NAPI_GRO_CB(skb)->flush = 0;
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_SKB_RECEIVE,
					  RUST_GRO_TEST_STAGE_ENTRY);
	ret = skb_gro_receive(p, skb);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, GRO_TEST_PACKET_LEN, p->len);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_SKB_RECEIVE,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	ret = skb_gro_receive(p, skb);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, GRO_TEST_PACKET_LEN, p->len);
	failures += 2;
	kfree_skb(skb);
	kfree_skb(p);

	p = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	gro_test_init_merge_source(p);
	NAPI_GRO_CB(skb)->data_offset = 0;
	NAPI_GRO_CB(skb)->flush = 0;
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_SKB_RECEIVE_LIST,
					  RUST_GRO_TEST_STAGE_ENTRY);
	ret = skb_gro_receive_list(p, skb);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, GRO_TEST_PACKET_LEN, p->len);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_SKB_RECEIVE_LIST,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	ret = skb_gro_receive_list(p, skb);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, GRO_TEST_PACKET_LEN, p->len);
	failures += 2;
	kfree_skb(skb);
	kfree_skb(p);

	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	NAPI_GRO_CB(skb)->count = 1;
	skb_shinfo(skb)->gso_size = 32;
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_COMPLETE,
					  RUST_GRO_TEST_STAGE_ENTRY);
	gro_complete(gro, skb);
	KUNIT_EXPECT_EQ(test, 32, skb_shinfo(skb)->gso_size);
	KUNIT_EXPECT_EQ(test, 0U, gro->rx_count);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_COMPLETE,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	gro_complete(gro, skb);
	KUNIT_EXPECT_EQ(test, 32, skb_shinfo(skb)->gso_size);
	KUNIT_EXPECT_EQ(test, 0U, gro->rx_count);
	failures += 2;
	kfree_skb(skb);

	return failures;
}

static noinline_for_stack unsigned int
gro_test_failure_flush(struct kunit *test, struct net_device *dev,
		       struct gro_node *gro)
{
	struct sk_buff *p, *skb;
	unsigned int failures = 0;

	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	list_add(&skb->list, &gro->hash[0].list);
	gro->hash[0].count = 1;
	gro->bitmask = BIT(0);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_FLUSH_CHAIN,
					  RUST_GRO_TEST_STAGE_ENTRY);
	__gro_flush_chain(gro, 0, false);
	KUNIT_EXPECT_EQ(test, 1, gro->hash[0].count);
	KUNIT_EXPECT_TRUE(test, gro->bitmask & BIT(0));
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_FLUSH_CHAIN,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	__gro_flush_chain(gro, 0, false);
	KUNIT_EXPECT_EQ(test, 1, gro->hash[0].count);
	KUNIT_EXPECT_TRUE(test, gro->bitmask & BIT(0));
	failures += 2;
	gro_cleanup(gro);
	gro_init(gro);

	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	list_add(&skb->list, &gro->hash[0].list);
	gro->hash[0].count = 1;
	gro->bitmask = BIT(0);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_FLUSH,
					  RUST_GRO_TEST_STAGE_ENTRY);
	__gro_flush(gro, false);
	KUNIT_EXPECT_EQ(test, 1, gro->hash[0].count);
	KUNIT_EXPECT_TRUE(test, gro->bitmask & BIT(0));
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_FLUSH,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	__gro_flush(gro, false);
	KUNIT_EXPECT_EQ(test, 1, gro->hash[0].count);
	KUNIT_EXPECT_TRUE(test, gro->bitmask & BIT(0));
	failures += 2;
	gro_cleanup(gro);
	gro_init(gro);

	p = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	list_add(&p->list, &gro->hash[0].list);
	gro->hash[0].count = 1;
	gro->bitmask = BIT(0);
	NAPI_GRO_CB(p)->same_flow = 1;
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_LIST_PREPARE,
					  RUST_GRO_TEST_STAGE_ENTRY);
	gro_list_prepare(&gro->hash[0].list, skb);
	KUNIT_EXPECT_EQ(test, 1U, (unsigned int)NAPI_GRO_CB(p)->same_flow);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_LIST_PREPARE,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	gro_list_prepare(&gro->hash[0].list, skb);
	KUNIT_EXPECT_EQ(test, 1U, (unsigned int)NAPI_GRO_CB(p)->same_flow);
	failures += 2;
	gro_cleanup(gro);
	gro_init(gro);
	kfree_skb(skb);

	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	NAPI_GRO_CB(skb)->data_offset = 0;
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_TRY_PULL,
					  RUST_GRO_TEST_STAGE_ENTRY);
	gro_try_pull_from_frag0(skb);
	KUNIT_EXPECT_EQ(test, 0U, NAPI_GRO_CB(skb)->data_offset);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_TRY_PULL,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	gro_try_pull_from_frag0(skb);
	KUNIT_EXPECT_EQ(test, 0U, NAPI_GRO_CB(skb)->data_offset);
	failures += 2;
	kfree_skb(skb);

	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	list_add(&skb->list, &gro->hash[0].list);
	gro->hash[0].count = 1;
	gro->bitmask = BIT(0);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_FLUSH_OLDEST,
					  RUST_GRO_TEST_STAGE_ENTRY);
	gro_flush_oldest(gro, &gro->hash[0].list);
	KUNIT_EXPECT_EQ(test, 1, gro->hash[0].count);
	KUNIT_EXPECT_TRUE(test, !list_empty(&gro->hash[0].list));
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_FLUSH_OLDEST,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	gro_flush_oldest(gro, &gro->hash[0].list);
	KUNIT_EXPECT_EQ(test, 1, gro->hash[0].count);
	KUNIT_EXPECT_TRUE(test, !list_empty(&gro->hash[0].list));
	failures += 2;
	gro_cleanup(gro);
	gro_init(gro);

	return failures;
}

static noinline_for_stack unsigned int
gro_test_failure_receive(struct kunit *test, struct net_device *dev,
			 struct gro_node *gro)
{
	struct sk_buff *skb;
	int ret;
	unsigned int failures = 0;

	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_DEV_RECEIVE,
					  RUST_GRO_TEST_STAGE_ENTRY);
	ret = dev_gro_receive(gro, skb);
	KUNIT_EXPECT_EQ(test, GRO_CONSUMED, ret);
	KUNIT_EXPECT_EQ(test, 0UL, gro->bitmask);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_DEV_RECEIVE,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	ret = dev_gro_receive(gro, skb);
	KUNIT_EXPECT_EQ(test, GRO_CONSUMED, ret);
	KUNIT_EXPECT_EQ(test, 0UL, gro->bitmask);
	failures += 2;
	kfree_skb(skb);

	rcu_read_lock();
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_FIND_RECEIVE,
					  RUST_GRO_TEST_STAGE_ENTRY);
	KUNIT_EXPECT_NULL(test, gro_find_receive_by_type(htons(GRO_TEST_TYPE)));
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_FIND_RECEIVE,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	KUNIT_EXPECT_NULL(test, gro_find_receive_by_type(htons(GRO_TEST_TYPE)));
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_FIND_COMPLETE,
					  RUST_GRO_TEST_STAGE_ENTRY);
	KUNIT_EXPECT_NULL(test,
			  gro_find_complete_by_type(htons(GRO_TEST_TYPE)));
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_FIND_COMPLETE,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	KUNIT_EXPECT_NULL(test,
			  gro_find_complete_by_type(htons(GRO_TEST_TYPE)));
	rcu_read_unlock();
	failures += 4;

	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_SKB_FINISH,
					  RUST_GRO_TEST_STAGE_ENTRY);
	ret = gro_skb_finish(gro, skb, GRO_NORMAL);
	KUNIT_EXPECT_EQ(test, GRO_NORMAL, ret);
	KUNIT_EXPECT_EQ(test, 0U, gro->rx_count);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_SKB_FINISH,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	ret = gro_skb_finish(gro, skb, GRO_NORMAL);
	KUNIT_EXPECT_EQ(test, GRO_NORMAL, ret);
	KUNIT_EXPECT_EQ(test, 0U, gro->rx_count);
	failures += 2;
	kfree_skb(skb);

	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_RECEIVE_SKB,
					  RUST_GRO_TEST_STAGE_ENTRY);
	ret = gro_receive_skb(gro, skb);
	KUNIT_EXPECT_EQ(test, GRO_CONSUMED, ret);
	KUNIT_EXPECT_EQ(test, 0U, gro->rx_count);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_RECEIVE_SKB,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	ret = gro_receive_skb(gro, skb);
	KUNIT_EXPECT_EQ(test, GRO_CONSUMED, ret);
	KUNIT_EXPECT_EQ(test, 0U, gro->rx_count);
	failures += 2;
	kfree_skb(skb);

	return failures;
}

static noinline_for_stack unsigned int
gro_test_failure_napi(struct kunit *test, struct net_device *dev,
		      struct napi_struct *napi)
{
	struct sk_buff *skb;
	int ret;
	unsigned int failures = 0;

	gro_init(&napi->gro);
	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_NAPI_REUSE,
					  RUST_GRO_TEST_STAGE_ENTRY);
	napi_reuse_skb(napi, skb);
	KUNIT_EXPECT_NULL(test, napi->skb);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_NAPI_REUSE,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	napi_reuse_skb(napi, skb);
	KUNIT_EXPECT_NULL(test, napi->skb);
	failures += 2;
	kfree_skb(skb);

	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_FRAGS_FINISH,
					  RUST_GRO_TEST_STAGE_ENTRY);
	ret = napi_frags_finish(napi, skb, GRO_NORMAL);
	KUNIT_EXPECT_EQ(test, GRO_NORMAL, ret);
	KUNIT_EXPECT_EQ(test, GRO_TEST_PACKET_LEN, skb_headlen(skb));
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_FRAGS_FINISH,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	ret = napi_frags_finish(napi, skb, GRO_NORMAL);
	KUNIT_EXPECT_EQ(test, GRO_NORMAL, ret);
	KUNIT_EXPECT_EQ(test, GRO_TEST_PACKET_LEN, skb_headlen(skb));
	failures += 2;
	kfree_skb(skb);

	skb = gro_test_alloc_eth_packet(test, dev);
	napi->skb = skb;
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_FRAGS_SKB,
					  RUST_GRO_TEST_STAGE_ENTRY);
	KUNIT_EXPECT_NULL(test, napi_frags_skb(napi));
	KUNIT_EXPECT_PTR_EQ(test, skb, napi->skb);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_FRAGS_SKB,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	KUNIT_EXPECT_NULL(test, napi_frags_skb(napi));
	KUNIT_EXPECT_PTR_EQ(test, skb, napi->skb);
	failures += 2;
	napi->skb = NULL;
	kfree_skb(skb);

	skb = gro_test_alloc_eth_packet(test, dev);
	napi->skb = skb;
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_GRO_FRAGS,
					  RUST_GRO_TEST_STAGE_ENTRY);
	ret = napi_gro_frags(napi);
	KUNIT_EXPECT_EQ(test, GRO_CONSUMED, ret);
	KUNIT_EXPECT_PTR_EQ(test, skb, napi->skb);
	rust_gro_aggregate_test_fail_next(RUST_GRO_TEST_ENTRY_GRO_FRAGS,
					  RUST_GRO_TEST_STAGE_PROGRESS);
	ret = napi_gro_frags(napi);
	KUNIT_EXPECT_EQ(test, GRO_CONSUMED, ret);
	KUNIT_EXPECT_PTR_EQ(test, skb, napi->skb);
	failures += 2;
	napi->skb = NULL;
	kfree_skb(skb);

	return failures;
}

static void gro_test_failure_recovery(struct kunit *test)
{
	struct net_device *dev = gro_test_alloc_netdev(test);
	struct napi_struct napi = {};
	struct gro_node gro = {};
	struct sk_buff *skb;
	unsigned int failures;
	int ret;

	gro_test_capture_init();
	napi.dev = dev;

	failures = gro_test_failure_init_merge(test, dev, &gro);
	failures += gro_test_failure_flush(test, dev, &gro);
	failures += gro_test_failure_receive(test, dev, &gro);
	failures += gro_test_failure_napi(test, dev, &napi);

	KUNIT_EXPECT_EQ(test, failures,
			rust_gro_aggregate_test_failure_count());
	KUNIT_EXPECT_EQ(
		test, 2U,
		rust_gro_aggregate_test_count(RUST_GRO_TEST_ENTRY_GRO_FRAGS,
					      RUST_GRO_TEST_STAGE_ROLLBACK));
	KUNIT_EXPECT_GE(
		test,
		rust_gro_aggregate_test_count(RUST_GRO_TEST_ENTRY_INIT,
					      RUST_GRO_TEST_STAGE_COMPLETE),
		1U);

	gro_init(&gro);
	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	ret = gro_receive_skb(&gro, skb);
	KUNIT_EXPECT_EQ(test, GRO_NORMAL, ret);
	gro_flush_normal(&gro, false);
	KUNIT_EXPECT_EQ(test, 0, gro.hash[0].count);
	gro_cleanup(&gro);
	gro_cleanup(&napi.gro);
	rust_gro_aggregate_test_reset();
}

static void gro_test_rust_trace(struct kunit *test)
{
	struct net_device *dev = gro_test_alloc_netdev(test);
	struct gro_node gro = {};
	struct sk_buff *skb;
	gro_result_t ret;

	gro_test_add_offload(test);
	gro_test_capture_init();
	gro_init(&gro);
	KUNIT_EXPECT_EQ(test, RUST_GRO_TEST_TRACE_INIT,
			rust_gro_aggregate_test_trace_at(0));
	KUNIT_EXPECT_EQ(test, RUST_GRO_TEST_TRACE_INIT_DONE,
			rust_gro_aggregate_test_trace_at(1));
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_gro_aggregate_test_count(RUST_GRO_TEST_ENTRY_INIT,
					      RUST_GRO_TEST_STAGE_COMPLETE));

	rust_gro_aggregate_test_reset();
	rust_gro_aggregate_test_scope(true);
	rust_gro_aggregate_test_capture(true);
	skb = gro_test_alloc_packet(test, dev, GRO_TEST_PACKET_LEN, 0);
	ret = gro_receive_skb(&gro, skb);
	KUNIT_EXPECT_EQ(test, GRO_HELD, ret);
	KUNIT_EXPECT_EQ(test, RUST_GRO_TEST_TRACE_ENTRY,
			rust_gro_aggregate_test_trace_at(0));
	KUNIT_EXPECT_EQ(test, RUST_GRO_TEST_TRACE_DEV_RECEIVE,
			rust_gro_aggregate_test_trace_at(1));
	KUNIT_EXPECT_EQ(test, RUST_GRO_TEST_TRACE_PREPARE,
			rust_gro_aggregate_test_trace_at(2));
	KUNIT_EXPECT_EQ(test, RUST_GRO_TEST_TRACE_FINISH,
			rust_gro_aggregate_test_trace_at(3));
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_gro_aggregate_test_count(RUST_GRO_TEST_ENTRY_RECEIVE_SKB,
					      RUST_GRO_TEST_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_gro_aggregate_test_count(RUST_GRO_TEST_ENTRY_DEV_RECEIVE,
					      RUST_GRO_TEST_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_gro_aggregate_test_count(RUST_GRO_TEST_ENTRY_LIST_PREPARE,
					      RUST_GRO_TEST_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_gro_aggregate_test_count(RUST_GRO_TEST_ENTRY_SKB_FINISH,
					      RUST_GRO_TEST_STAGE_COMPLETE));

	gro_flush_normal(&gro, false);
	KUNIT_EXPECT_EQ(test, 0, gro.hash[0].count);
	gro_cleanup(&gro);
	rust_gro_aggregate_test_reset();
}
#endif

static struct kunit_case gro_aggregate_test_cases[] = {
	KUNIT_CASE(gro_test_init_and_cleanup),
	KUNIT_CASE(gro_test_merge_and_list),
	KUNIT_CASE(gro_test_receive_and_flush),
	KUNIT_CASE(gro_test_frag_receive),
	KUNIT_CASE(gro_test_concurrent),
#ifdef CONFIG_RUST_GRO_AGGREGATE_STATE
	KUNIT_CASE(gro_test_native_reuse),
	KUNIT_CASE(gro_test_failure_recovery),
	KUNIT_CASE(gro_test_rust_trace),
#endif
	{}
};

static struct kunit_suite gro_aggregate_test_suite = {
	.name = "gro_aggregate_state",
	.test_cases = gro_aggregate_test_cases,
};

kunit_test_suite(gro_aggregate_test_suite);

MODULE_DESCRIPTION("KUnit tests for GRO aggregate state");
MODULE_LICENSE("GPL");
