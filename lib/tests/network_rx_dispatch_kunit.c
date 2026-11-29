// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/etherdevice.h>
#include <linux/if_vlan.h>
#include <linux/kthread.h>
#include <linux/list.h>
#include <linux/netdevice.h>
#include <linux/network-rx-dispatch-rust.h>
#include <linux/rtnetlink.h>
#include <linux/skbuff.h>
#include <net/sock.h>

#define RX_TEST_WORKERS		4
#define RX_TEST_ITERATIONS	32
#define RX_TEST_TIMEOUT		(5 * HZ)
#define RX_TEST_PROTOCOL	htons(0x88b5)

struct rx_test_protocol {
	struct packet_type pt;
	atomic_t deliveries;
	struct completion *delivered;
};

struct rx_test_worker {
	struct completion done;
	struct net_device *dev;
	unsigned int errors;
};

static netdev_tx_t rx_test_start_xmit(struct sk_buff *skb,
				      struct net_device *dev)
{
	kfree_skb(skb);
	return NETDEV_TX_OK;
}

static const struct net_device_ops rx_test_netdev_ops = {
	.ndo_start_xmit = rx_test_start_xmit,
};

static void rx_test_setup(struct net_device *dev)
{
	ether_setup(dev);
	dev->netdev_ops = &rx_test_netdev_ops;
}

static struct net_device *rx_test_alloc_dev(void)
{
	return alloc_netdev(0, "rnx%d", NET_NAME_UNKNOWN, rx_test_setup);
}

static int rx_test_deliver(struct sk_buff *skb, struct net_device *dev,
			   struct packet_type *pt,
			   struct net_device *orig_dev)
{
	struct rx_test_protocol *protocol =
		container_of(pt, struct rx_test_protocol, pt);

	atomic_inc(&protocol->deliveries);
	if (protocol->delivered)
		complete(protocol->delivered);
	kfree_skb(skb);
	return NET_RX_SUCCESS;
}

static void rx_test_deliver_list(struct list_head *head,
				 struct packet_type *pt,
				 struct net_device *orig_dev)
{
	struct rx_test_protocol *protocol =
		container_of(pt, struct rx_test_protocol, pt);
	struct sk_buff *skb, *next;

	list_for_each_entry_safe(skb, next, head, list) {
		skb_list_del_init(skb);
		atomic_inc(&protocol->deliveries);
		kfree_skb(skb);
	}
	if (protocol->delivered)
		complete(protocol->delivered);
}

static void rx_test_protocol_init(struct rx_test_protocol *protocol,
				  struct net_device *dev, bool list_func,
				  struct completion *delivered)
{
	memset(protocol, 0, sizeof(*protocol));
	protocol->pt.type = RX_TEST_PROTOCOL;
	protocol->pt.dev = dev;
	protocol->pt.func = rx_test_deliver;
	if (list_func)
		protocol->pt.list_func = rx_test_deliver_list;
	atomic_set(&protocol->deliveries, 0);
	protocol->delivered = delivered;
}

static struct sk_buff *rx_test_skb(struct net_device *dev)
{
	struct sk_buff *skb = alloc_skb(128, GFP_KERNEL);

	if (!skb)
		return NULL;
	skb->dev = dev;
	skb->protocol = RX_TEST_PROTOCOL;
	skb->pkt_type = PACKET_HOST;
	skb_reset_mac_header(skb);
	skb_reset_network_header(skb);
	skb_reset_transport_header(skb);
	return skb;
}

static int rx_test_receive(struct sk_buff *skb)
{
	int ret;

	local_bh_disable();
	ret = netif_receive_skb(skb);
	local_bh_enable();
	return ret;
}

static u64 rx_test_dropped(struct net_device *dev)
{
	struct rtnl_link_stats64 stats = {};

	dev_get_stats(dev, &stats);
	return stats.rx_dropped;
}

static rx_handler_result_t rx_test_handler_pass(struct sk_buff **pskb)
{
	return RX_HANDLER_PASS;
}

static rx_handler_result_t rx_test_handler_exact(struct sk_buff **pskb)
{
	return RX_HANDLER_EXACT;
}

static rx_handler_result_t rx_test_handler_consumed(struct sk_buff **pskb)
{
	kfree_skb(*pskb);
	*pskb = NULL;
	return RX_HANDLER_CONSUMED;
}

static rx_handler_result_t rx_test_handler_another(struct sk_buff **pskb)
{
	struct net_device *dev = rcu_dereference((*pskb)->dev->rx_handler_data);

	(*pskb)->dev = dev;
	return RX_HANDLER_ANOTHER;
}

static void rx_test_handler_registration(struct kunit *test)
{
	struct net_device *dev = rx_test_alloc_dev();
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	rtnl_lock();
	KUNIT_EXPECT_FALSE(test, netdev_is_rx_handler_busy(dev));
	ret = netdev_rx_handler_register(dev, rx_test_handler_pass, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, netdev_is_rx_handler_busy(dev));
	ret = netdev_rx_handler_register(dev, rx_test_handler_exact, NULL);
	KUNIT_EXPECT_EQ(test, -EBUSY, ret);
	netdev_rx_handler_unregister(dev);
	KUNIT_EXPECT_FALSE(test, netdev_is_rx_handler_busy(dev));
	rtnl_unlock();
	free_netdev(dev);
}

static void rx_test_single_and_wildcard(struct kunit *test)
{
	struct rx_test_protocol wildcard;
	struct rx_test_protocol specific;
	struct net_device *dev = rx_test_alloc_dev();
	struct sk_buff *skb;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0, register_netdev(dev));
	rx_test_protocol_init(&wildcard, NULL, false, NULL);
	rx_test_protocol_init(&specific, dev, false, NULL);
	dev_add_pack(&wildcard.pt);
	dev_add_pack(&specific.pt);

	skb = rx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_EXPECT_EQ(test, NET_RX_SUCCESS, rx_test_receive(skb));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&wildcard.deliveries));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&specific.deliveries));

	dev_remove_pack(&specific.pt);
	dev_remove_pack(&wildcard.pt);
	unregister_netdev(dev);
	free_netdev(dev);
}

static void rx_test_exact_handler(struct kunit *test)
{
	struct rx_test_protocol wildcard;
	struct rx_test_protocol specific;
	struct net_device *dev = rx_test_alloc_dev();
	struct sk_buff *skb;
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0, register_netdev(dev));
	rx_test_protocol_init(&wildcard, NULL, false, NULL);
	rx_test_protocol_init(&specific, dev, false, NULL);
	dev_add_pack(&wildcard.pt);
	dev_add_pack(&specific.pt);
	rtnl_lock();
	ret = netdev_rx_handler_register(dev, rx_test_handler_exact, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret);
	rtnl_unlock();

	skb = rx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_EXPECT_EQ(test, NET_RX_SUCCESS, rx_test_receive(skb));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&wildcard.deliveries));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&specific.deliveries));

	rtnl_lock();
	netdev_rx_handler_unregister(dev);
	rtnl_unlock();
	dev_remove_pack(&specific.pt);
	dev_remove_pack(&wildcard.pt);
	unregister_netdev(dev);
	free_netdev(dev);
}

static void rx_test_consumed_handler(struct kunit *test)
{
	struct rx_test_protocol protocol;
	struct net_device *dev = rx_test_alloc_dev();
	struct sk_buff *skb;
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0, register_netdev(dev));
	rx_test_protocol_init(&protocol, dev, false, NULL);
	dev_add_pack(&protocol.pt);
	rtnl_lock();
	ret = netdev_rx_handler_register(dev, rx_test_handler_consumed, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret);
	rtnl_unlock();

	skb = rx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_EXPECT_EQ(test, NET_RX_SUCCESS, rx_test_receive(skb));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&protocol.deliveries));

	rtnl_lock();
	netdev_rx_handler_unregister(dev);
	rtnl_unlock();
	dev_remove_pack(&protocol.pt);
	unregister_netdev(dev);
	free_netdev(dev);
}

static void rx_test_another_round(struct kunit *test)
{
	struct rx_test_protocol first_protocol;
	struct rx_test_protocol second_protocol;
	struct net_device *first = rx_test_alloc_dev();
	struct net_device *second = rx_test_alloc_dev();
	struct sk_buff *skb;
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);
	KUNIT_ASSERT_EQ(test, 0, register_netdev(first));
	KUNIT_ASSERT_EQ(test, 0, register_netdev(second));
	rx_test_protocol_init(&first_protocol, first, false, NULL);
	rx_test_protocol_init(&second_protocol, second, false, NULL);
	dev_add_pack(&first_protocol.pt);
	dev_add_pack(&second_protocol.pt);
	rtnl_lock();
	ret = netdev_rx_handler_register(first, rx_test_handler_another, second);
	KUNIT_EXPECT_EQ(test, 0, ret);
	rtnl_unlock();

	skb = rx_test_skb(first);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_EXPECT_EQ(test, NET_RX_SUCCESS, rx_test_receive(skb));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&first_protocol.deliveries));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&second_protocol.deliveries));

	rtnl_lock();
	netdev_rx_handler_unregister(first);
	rtnl_unlock();
	dev_remove_pack(&second_protocol.pt);
	dev_remove_pack(&first_protocol.pt);
	unregister_netdev(second);
	unregister_netdev(first);
	free_netdev(second);
	free_netdev(first);
}

static void rx_test_list_delivery(struct kunit *test)
{
	struct rx_test_protocol protocol;
	struct net_device *dev = rx_test_alloc_dev();
	struct sk_buff *skbs[3];
	LIST_HEAD(head);
	unsigned int index;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0, register_netdev(dev));
	rx_test_protocol_init(&protocol, dev, true, NULL);
	dev_add_pack(&protocol.pt);

	for (index = 0; index < ARRAY_SIZE(skbs); index++) {
		skbs[index] = rx_test_skb(dev);
		KUNIT_ASSERT_NOT_NULL(test, skbs[index]);
		list_add_tail(&skbs[index]->list, &head);
	}
	local_bh_disable();
	netif_receive_skb_list(&head);
	local_bh_enable();
	KUNIT_EXPECT_TRUE(test, list_empty(&head));
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(skbs),
			atomic_read(&protocol.deliveries));

	dev_remove_pack(&protocol.pt);
	unregister_netdev(dev);
	free_netdev(dev);
}

static void rx_test_vlan_tag_path(struct kunit *test)
{
	struct rx_test_protocol protocol;
	struct net_device *dev = rx_test_alloc_dev();
	struct sk_buff *skb;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0, register_netdev(dev));
	rx_test_protocol_init(&protocol, dev, false, NULL);
	dev_add_pack(&protocol.pt);

	skb = rx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	__vlan_hwaccel_put_tag(skb, htons(ETH_P_8021Q), 0);
	KUNIT_EXPECT_EQ(test, NET_RX_SUCCESS, rx_test_receive(skb));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&protocol.deliveries));

	dev_remove_pack(&protocol.pt);
	unregister_netdev(dev);
	free_netdev(dev);
}

static void rx_test_vlan_untag_path(struct kunit *test)
{
	struct rx_test_protocol protocol;
	struct net_device *dev = rx_test_alloc_dev();
	struct sk_buff *skb;
	struct vlan_hdr *vhdr;
	struct ethhdr *eth;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0, register_netdev(dev));
	rx_test_protocol_init(&protocol, dev, false, NULL);
	dev_add_pack(&protocol.pt);

	skb = alloc_skb(128, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	skb_reserve(skb, NET_SKB_PAD);
	skb->dev = dev;
	skb->pkt_type = PACKET_HOST;
	skb_reset_mac_header(skb);
	eth = skb_put(skb, ETH_HLEN);
	memset(eth, 0, ETH_HLEN);
	eth->h_proto = htons(ETH_P_8021Q);
	vhdr = skb_put(skb, VLAN_HLEN + ETH_TLEN);
	vhdr->h_vlan_TCI = 0;
	vhdr->h_vlan_encapsulated_proto = RX_TEST_PROTOCOL;
	*(__be16 *)(vhdr + 1) = 0;
	skb_pull(skb, ETH_HLEN);
	skb->protocol = htons(ETH_P_8021Q);

	KUNIT_EXPECT_EQ(test, NET_RX_SUCCESS, rx_test_receive(skb));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&protocol.deliveries));

	dev_remove_pack(&protocol.pt);
	unregister_netdev(dev);
	free_netdev(dev);
}

static void rx_test_skip_classify_still_delivers(struct kunit *test)
{
	struct rx_test_protocol protocol;
	struct net_device *dev = rx_test_alloc_dev();
	struct sk_buff *skb;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0, register_netdev(dev));
	rx_test_protocol_init(&protocol, dev, false, NULL);
	dev_add_pack(&protocol.pt);

	skb = rx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	skb->tc_skip_classify = 1;
	KUNIT_EXPECT_EQ(test, NET_RX_SUCCESS, rx_test_receive(skb));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&protocol.deliveries));

	dev_remove_pack(&protocol.pt);
	unregister_netdev(dev);
	free_netdev(dev);
}

static void rx_test_pfmemalloc_isolation(struct kunit *test)
{
	struct rx_test_protocol protocol;
	struct net_device *dev = rx_test_alloc_dev();
	struct sk_buff *skb;
	u64 before;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0, register_netdev(dev));
	rx_test_protocol_init(&protocol, dev, false, NULL);
	dev_add_pack(&protocol.pt);
	skb = rx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	skb->pfmemalloc = 1;
	before = rx_test_dropped(dev);

	static_branch_inc(&memalloc_socks_key);
	KUNIT_EXPECT_EQ(test, NET_RX_DROP, rx_test_receive(skb));
	static_branch_dec(&memalloc_socks_key);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&protocol.deliveries));
	KUNIT_EXPECT_EQ(test, before + 1, rx_test_dropped(dev));

	dev_remove_pack(&protocol.pt);
	unregister_netdev(dev);
	free_netdev(dev);
}

static void rx_test_missing_protocol_drop(struct kunit *test)
{
	struct net_device *dev = rx_test_alloc_dev();
	struct sk_buff *skb;
	u64 before;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0, register_netdev(dev));
	before = rx_test_dropped(dev);
	skb = rx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_EXPECT_EQ(test, NET_RX_DROP, rx_test_receive(skb));
	KUNIT_EXPECT_EQ(test, before + 1, rx_test_dropped(dev));

	unregister_netdev(dev);
	free_netdev(dev);
}

static int rx_test_worker(void *data)
{
	struct rx_test_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < RX_TEST_ITERATIONS; iteration++) {
		struct sk_buff *skb = rx_test_skb(worker->dev);

		if (!skb) {
			worker->errors++;
			break;
		}
		if (rx_test_receive(skb) != NET_RX_SUCCESS)
			worker->errors++;
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void rx_test_concurrent_dispatch(struct kunit *test)
{
	struct rx_test_protocol protocol;
	struct rx_test_worker workers[RX_TEST_WORKERS] = {};
	struct task_struct *tasks[RX_TEST_WORKERS] = {};
	struct net_device *dev = rx_test_alloc_dev();
	bool timed_out = false;
	unsigned int index;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0, register_netdev(dev));
	rx_test_protocol_init(&protocol, dev, false, NULL);
	dev_add_pack(&protocol.pt);

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		workers[index].dev = dev;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(rx_test_worker, &workers[index],
					   "rx-dispatch-kunit-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 RX_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, workers[index].errors);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	KUNIT_EXPECT_EQ(test, RX_TEST_WORKERS * RX_TEST_ITERATIONS,
			atomic_read(&protocol.deliveries));

	dev_remove_pack(&protocol.pt);
	unregister_netdev(dev);
	free_netdev(dev);
}

#ifdef CONFIG_RUST_NETWORK_RX_DISPATCH
static void rx_test_backlog_delivery(struct kunit *test)
{
	struct rx_test_protocol protocol;
	struct net_device *dev = rx_test_alloc_dev();
	struct sk_buff *skb;
	DECLARE_COMPLETION_ONSTACK(delivered);
	unsigned long timeout;
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0, register_netdev(dev));
	rtnl_lock();
	ret = dev_open(dev, NULL);
	rtnl_unlock();
	KUNIT_ASSERT_EQ(test, 0, ret);
	rx_test_protocol_init(&protocol, NULL, false, &delivered);
	dev_add_pack(&protocol.pt);
	skb = rx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);

	ret = netif_rx(skb);
	KUNIT_EXPECT_EQ(test, NET_RX_SUCCESS, ret);
	timeout = wait_for_completion_timeout(&delivered, RX_TEST_TIMEOUT);
	KUNIT_EXPECT_NE(test, 0, timeout);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&protocol.deliveries));

	dev_remove_pack(&protocol.pt);
	rtnl_lock();
	dev_close(dev);
	rtnl_unlock();
	unregister_netdev(dev);
	free_netdev(dev);
}

static void rx_test_injected_failures(struct kunit *test)
{
	struct rx_test_protocol protocol;
	struct net_device *dev = rx_test_alloc_dev();
	struct sk_buff *skb;
	unsigned int before;
	u64 dropped_before;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0, register_netdev(dev));
	rx_test_protocol_init(&protocol, dev, false, NULL);
	dev_add_pack(&protocol.pt);
	rust_network_rx_test_reset();

	before = rust_network_rx_test_failure_count();
	dropped_before = rx_test_dropped(dev);
	rust_network_rx_test_fail_next(RUST_NETWORK_RX_TEST_FAIL_BACKLOG);
	skb = rx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_EXPECT_EQ(test, NET_RX_DROP, netif_rx(skb));
	KUNIT_EXPECT_EQ(test, before + 1, rust_network_rx_test_failure_count());
	KUNIT_EXPECT_EQ(test, dropped_before + 1, rx_test_dropped(dev));

	before = rust_network_rx_test_failure_count();
	dropped_before = rx_test_dropped(dev);
	rust_network_rx_test_fail_next(RUST_NETWORK_RX_TEST_FAIL_GENERIC_XDP);
	skb = rx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_EXPECT_EQ(test, NET_RX_DROP, rx_test_receive(skb));
	KUNIT_EXPECT_EQ(test, before + 1, rust_network_rx_test_failure_count());
	KUNIT_EXPECT_EQ(test, dropped_before, rx_test_dropped(dev));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&protocol.deliveries));

	dev_remove_pack(&protocol.pt);
	unregister_netdev(dev);
	free_netdev(dev);
	rust_network_rx_test_reset();
}
#endif

static struct kunit_case network_rx_dispatch_test_cases[] = {
	KUNIT_CASE(rx_test_handler_registration),
	KUNIT_CASE(rx_test_single_and_wildcard),
	KUNIT_CASE(rx_test_exact_handler),
	KUNIT_CASE(rx_test_consumed_handler),
	KUNIT_CASE(rx_test_another_round),
	KUNIT_CASE(rx_test_list_delivery),
	KUNIT_CASE(rx_test_vlan_tag_path),
	KUNIT_CASE(rx_test_vlan_untag_path),
	KUNIT_CASE(rx_test_skip_classify_still_delivers),
	KUNIT_CASE(rx_test_pfmemalloc_isolation),
	KUNIT_CASE(rx_test_missing_protocol_drop),
	KUNIT_CASE(rx_test_concurrent_dispatch),
#ifdef CONFIG_RUST_NETWORK_RX_DISPATCH
	KUNIT_CASE(rx_test_backlog_delivery),
	KUNIT_CASE(rx_test_injected_failures),
#endif
	{}
};

static struct kunit_suite network_rx_dispatch_test_suite = {
	.name = "network_rx_dispatch",
	.test_cases = network_rx_dispatch_test_cases,
};

kunit_test_suite(network_rx_dispatch_test_suite);

MODULE_DESCRIPTION("KUnit tests for network receive dispatch");
MODULE_LICENSE("GPL");
