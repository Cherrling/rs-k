// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cred.h>
#include <linux/if_arp.h>
#include <linux/if_ether.h>
#include <linux/ipv6-route-lookup-state-rust.h>
#include <linux/kthread.h>
#include <linux/netdevice.h>
#include <linux/slab.h>
#include <linux/skbuff.h>
#include <net/flow.h>
#include <net/ip6_fib.h>
#include <net/ip6_route.h>
#include <net/ndisc.h>
#include <net/net_namespace.h>

#define IPV6_ROUTE_TEST_WORKERS 4
#define IPV6_ROUTE_TEST_ROUNDS 128

struct ipv6_route_test_context {
	struct net_device *dev;
	struct completion started;
	struct completion done;
	atomic_t stop;
	atomic_t iterations;
	atomic_t errors;
};

static struct net_device *ipv6_route_test_dev(struct kunit *test)
{
	struct net_device *dev = init_net.loopback_dev;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	return dev;
}

static struct fib6_table *ipv6_route_test_table(struct kunit *test)
{
	struct fib6_table *table = fib6_get_table(&init_net, RT6_TABLE_MAIN);

	KUNIT_ASSERT_NOT_NULL(test, table);
	return table;
}

static void ipv6_route_test_delete_route(void *data)
{
	struct in6_addr *daddr = data;
	struct fib6_info *found = NULL;
	struct fib6_info *rt;
	struct fib6_node *node;
	struct fib6_table *table;

	table = fib6_get_table(&init_net, RT6_TABLE_MAIN);
	if (!table)
		goto out;

	rcu_read_lock();
	node = fib6_locate(&table->tb6_root, daddr, 128, NULL, 0, true);
	if (node) {
		for_each_fib6_node_rt_rcu(node) {
			if (!ipv6_addr_equal(&rt->fib6_dst.addr, daddr) ||
			    rt->fib6_dst.plen != 128)
				continue;
			if (fib6_info_hold_safe(rt))
				found = rt;
			break;
		}
	}
	rcu_read_unlock();

	if (found)
		ip6_del_rt(&init_net, found, true);
out:
	kfree(daddr);
}

static struct in6_addr *ipv6_route_test_add_route(struct kunit *test,
						  struct net_device *dev)
{
	struct fib6_config config = {
		.fc_table = RT6_TABLE_MAIN,
		.fc_metric = 1024,
		.fc_dst_len = 128,
		.fc_ifindex = dev->ifindex,
		.fc_flags = RTF_UP,
		.fc_protocol = RTPROT_KERNEL,
		.fc_type = RTN_UNICAST,
		.fc_ignore_dev_down = 1,
		.fc_nlinfo.nl_net = &init_net,
	};
	struct in6_addr *daddr;

	daddr = kmalloc_obj(*daddr, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, daddr);
	*daddr = in6addr_any;
	daddr->s6_addr[0] = 0x20;
	daddr->s6_addr[1] = 0x01;
	daddr->s6_addr[2] = 0x0d;
	daddr->s6_addr[3] = 0xb8;
	daddr->s6_addr[15] = 0x11;
	config.fc_dst = *daddr;

	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action_or_reset(
				test, ipv6_route_test_delete_route, daddr));
	KUNIT_ASSERT_EQ(test, 0, ip6_route_add(&config, GFP_KERNEL, NULL));
	return daddr;
}

static void ipv6_route_test_flow_init(struct flowi6 *fl6)
{
	memset(fl6, 0, sizeof(*fl6));
	fl6->daddr = in6addr_loopback;
	fl6->flowi6_proto = IPPROTO_UDP;
}

static struct sk_buff *ipv6_route_test_skb(struct net_device *dev)
{
	struct sk_buff *skb;
	struct ipv6hdr *iph;
	struct rd_msg *msg;

	skb = alloc_skb(192, GFP_KERNEL);
	if (!skb)
		return NULL;

	skb_reserve(skb, NET_SKB_PAD);
	iph = skb_put(skb, sizeof(*iph));
	msg = skb_put(skb, sizeof(*msg));
	memset(iph, 0, sizeof(*iph));
	memset(msg, 0, sizeof(*msg));
	skb_reset_network_header(skb);
	skb_set_transport_header(skb, sizeof(*iph));

	ip6_flow_hdr(iph, 0, 0);
	iph->payload_len = htons(sizeof(*msg));
	iph->nexthdr = IPPROTO_ICMPV6;
	iph->hop_limit = 64;
	iph->saddr = in6addr_loopback;
	iph->daddr = in6addr_loopback;
	skb->dev = dev;
	skb->protocol = htons(ETH_P_IPV6);
	return skb;
}

static void ipv6_route_test_abort_skb(void *data)
{
	kfree_skb(data);
}

static void ipv6_route_test_alloc_state(struct kunit *test)
{
	struct net_device *dev = ipv6_route_test_dev(test);
	struct rt6_info *rt;

	rt = ip6_dst_alloc(&init_net, dev, 0);
	KUNIT_ASSERT_NOT_NULL(test, rt);
	KUNIT_EXPECT_EQ(test, 0U, rt->rt6i_flags);
	KUNIT_EXPECT_NULL(test, rt->from);
	KUNIT_EXPECT_TRUE(test, ipv6_addr_any(&rt->rt6i_gateway));
	KUNIT_EXPECT_EQ(test, 0, rt->dst.error);
	dst_release(&rt->dst);

	rt = ip6_dst_alloc(&init_net, dev, DST_NOCOUNT);
	KUNIT_ASSERT_NOT_NULL(test, rt);
	KUNIT_EXPECT_TRUE(test, rt->dst.flags & DST_NOCOUNT);
	dst_release(&rt->dst);
}

static void ipv6_route_test_lookup(struct kunit *test)
{
	struct fib6_table *table = ipv6_route_test_table(test);
	struct net_device *dev = ipv6_route_test_dev(test);
	struct in6_addr *daddr = ipv6_route_test_add_route(test, dev);
	struct flowi6 fl6;
	struct dst_entry *dst;
	struct rt6_info *rt;

	ipv6_route_test_flow_init(&fl6);
	fl6.daddr = *daddr;
	dst = ip6_route_lookup(&init_net, &fl6, NULL, 0);
	KUNIT_ASSERT_NOT_NULL(test, dst);
	KUNIT_EXPECT_EQ(test, 0, dst->error);
	dst_release(dst);

	rt = rt6_lookup(&init_net, daddr, NULL, 0, NULL, 0);
	KUNIT_ASSERT_NOT_NULL(test, rt);
	KUNIT_EXPECT_EQ(test, 0, rt->dst.error);
	ip6_rt_put(rt);

	ipv6_route_test_flow_init(&fl6);
	fl6.daddr = *daddr;
	dst = ip6_route_output_flags(&init_net, NULL, &fl6, 0);
	KUNIT_ASSERT_NOT_NULL(test, dst);
	KUNIT_EXPECT_EQ(test, LOOPBACK_IFINDEX, fl6.flowi6_iif);
	KUNIT_EXPECT_EQ(test, 0, dst->error);
	dst_release(dst);

	ipv6_route_test_flow_init(&fl6);
	fl6.daddr = *daddr;
	rt = ip6_pol_route(&init_net, table, 0, &fl6, NULL, 0);
	KUNIT_ASSERT_NOT_NULL(test, rt);
	KUNIT_EXPECT_EQ(test, 0, rt->dst.error);
	ip6_rt_put(rt);
}

static void ipv6_route_test_input_and_exceptions(struct kunit *test)
{
	struct net_device *dev = ipv6_route_test_dev(test);
	struct sk_buff *skb = ipv6_route_test_skb(dev);

	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action_or_reset(
				test, ipv6_route_test_abort_skb, skb));

	ip6_update_pmtu(skb, &init_net, htons(65535), 0, 0, current_uid());
	ip6_redirect(skb, &init_net, 0, 0, current_uid());
	ip6_route_input(skb);
	KUNIT_EXPECT_NOT_NULL(test, skb_dst(skb));
}

static int ipv6_route_test_worker(void *data)
{
	struct ipv6_route_test_context *context = data;
	struct net_device *dev = context->dev;
	unsigned int count = 0;

	complete(&context->started);
	while (!atomic_read(&context->stop)) {
		struct flowi6 fl6;
		struct dst_entry *dst;
		struct rt6_info *allocated;

		ipv6_route_test_flow_init(&fl6);
		dst = ip6_route_output_flags(&init_net, NULL, &fl6, 0);
		if (!dst || dst->error != -ENETUNREACH)
			atomic_inc(&context->errors);
		else
			dst_release(dst);

		allocated = ip6_dst_alloc(&init_net, dev, 0);
		if (!allocated) {
			atomic_inc(&context->errors);
		} else {
			if (allocated->rt6i_flags || allocated->from)
				atomic_inc(&context->errors);
			dst_release(&allocated->dst);
		}

		count++;
		atomic_set(&context->iterations, count);
		if (!(count & 63))
			cond_resched();
	}

	complete(&context->done);
	return 0;
}

static void ipv6_route_test_concurrent(struct kunit *test)
{
	struct ipv6_route_test_context contexts[IPV6_ROUTE_TEST_WORKERS] = {};
	struct task_struct *tasks[IPV6_ROUTE_TEST_WORKERS] = {};
	struct net_device *dev = ipv6_route_test_dev(test);
	unsigned int index;
	unsigned long timeout;
	bool timed_out = false;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}
	timeout = msecs_to_jiffies(5000);

	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		contexts[index].dev = dev;
		atomic_set(&contexts[index].stop, 0);
		atomic_set(&contexts[index].iterations, 0);
		atomic_set(&contexts[index].errors, 0);
		init_completion(&contexts[index].started);
		init_completion(&contexts[index].done);
		tasks[index] = kthread_run(ipv6_route_test_worker,
					   &contexts[index],
					   "ipv6-route-worker-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(contexts); index++)
		if (!wait_for_completion_timeout(&contexts[index].started,
						 timeout))
			timed_out = true;

	while (true) {
		bool done = true;

		for (index = 0; index < ARRAY_SIZE(contexts); index++)
			done &= atomic_read(&contexts[index].iterations) >=
				IPV6_ROUTE_TEST_ROUNDS;
		if (done)
			break;
		if (msleep_interruptible(1))
			break;
	}

	for (index = 0; index < ARRAY_SIZE(contexts); index++)
		atomic_set(&contexts[index].stop, 1);
	for (index = 0; index < ARRAY_SIZE(contexts); index++)
		if (!wait_for_completion_timeout(&contexts[index].done,
						 timeout))
			timed_out = true;

	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_GE(test, atomic_read(&contexts[index].iterations),
				IPV6_ROUTE_TEST_ROUNDS);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&contexts[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_IPV6_ROUTE_LOOKUP_STATE
static void ipv6_route_test_capture_init(void)
{
	rust_ipv6_route_lookup_test_reset();
	rust_ipv6_route_lookup_test_scope(true);
	rust_ipv6_route_lookup_test_capture(true);
}

static void ipv6_route_test_failure_recovery(struct kunit *test)
{
	struct net_device *dev = ipv6_route_test_dev(test);
	struct fib6_table *table = ipv6_route_test_table(test);
	struct flowi6 fl6;
	struct dst_entry *dst;
	struct rt6_info *rt;
	struct sk_buff *skb;
	unsigned int failures = 0;

	ipv6_route_test_capture_init();

	rust_ipv6_route_lookup_test_fail_next(RUST_IPV6_ROUTE_TEST_ENTRY_ALLOC,
					      RUST_IPV6_ROUTE_TEST_STAGE_ENTRY);
	KUNIT_EXPECT_NULL(test, ip6_dst_alloc(&init_net, dev, 0));
	failures++;
	rust_ipv6_route_lookup_test_fail_next(
		RUST_IPV6_ROUTE_TEST_ENTRY_ALLOC,
		RUST_IPV6_ROUTE_TEST_STAGE_PROGRESS);
	KUNIT_EXPECT_NULL(test, ip6_dst_alloc(&init_net, dev, 0));
	failures++;
	rt = ip6_dst_alloc(&init_net, dev, 0);
	KUNIT_ASSERT_NOT_NULL(test, rt);
	dst_release(&rt->dst);

	ipv6_route_test_flow_init(&fl6);
	rust_ipv6_route_lookup_test_fail_next(
		RUST_IPV6_ROUTE_TEST_ENTRY_POL_LOOKUP,
		RUST_IPV6_ROUTE_TEST_STAGE_ENTRY);
	KUNIT_EXPECT_NULL(test, ip6_pol_route_lookup(&init_net, table, &fl6,
						     NULL, 0));
	failures++;

	ipv6_route_test_flow_init(&fl6);
	rust_ipv6_route_lookup_test_fail_next(
		RUST_IPV6_ROUTE_TEST_ENTRY_ROUTE_LOOKUP,
		RUST_IPV6_ROUTE_TEST_STAGE_ENTRY);
	KUNIT_EXPECT_NULL(test, ip6_route_lookup(&init_net, &fl6, NULL, 0));
	failures++;

	rust_ipv6_route_lookup_test_fail_next(
		RUST_IPV6_ROUTE_TEST_ENTRY_RT6_LOOKUP,
		RUST_IPV6_ROUTE_TEST_STAGE_ENTRY);
	KUNIT_EXPECT_NULL(test, rt6_lookup(&init_net, &in6addr_loopback, NULL,
					   0, NULL, 0));
	failures++;

	ipv6_route_test_flow_init(&fl6);
	rust_ipv6_route_lookup_test_fail_next(
		RUST_IPV6_ROUTE_TEST_ENTRY_POL_ROUTE,
		RUST_IPV6_ROUTE_TEST_STAGE_ENTRY);
	KUNIT_EXPECT_NULL(test,
			  ip6_pol_route(&init_net, table, 0, &fl6, NULL, 0));
	failures++;

	ipv6_route_test_flow_init(&fl6);
	fl6.flowi6_iif = LOOPBACK_IFINDEX;
	rust_ipv6_route_lookup_test_fail_next(
		RUST_IPV6_ROUTE_TEST_ENTRY_POL_INPUT,
		RUST_IPV6_ROUTE_TEST_STAGE_ENTRY);
	KUNIT_EXPECT_NULL(test,
			  ip6_pol_route_input(&init_net, table, &fl6, NULL, 0));
	failures++;

	ipv6_route_test_flow_init(&fl6);
	rust_ipv6_route_lookup_test_fail_next(
		RUST_IPV6_ROUTE_TEST_ENTRY_INPUT_LOOKUP,
		RUST_IPV6_ROUTE_TEST_STAGE_ENTRY);
	KUNIT_EXPECT_NULL(test, ip6_route_input_lookup(&init_net, dev, &fl6,
						       NULL, 0));
	failures++;

	skb = ipv6_route_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action_or_reset(
				test, ipv6_route_test_abort_skb, skb));
	rust_ipv6_route_lookup_test_fail_next(
		RUST_IPV6_ROUTE_TEST_ENTRY_ROUTE_INPUT,
		RUST_IPV6_ROUTE_TEST_STAGE_ENTRY);
	ip6_route_input(skb);
	KUNIT_EXPECT_NULL(test, skb_dst(skb));
	failures++;

	ipv6_route_test_flow_init(&fl6);
	fl6.flowi6_oif = 0;
	rust_ipv6_route_lookup_test_fail_next(
		RUST_IPV6_ROUTE_TEST_ENTRY_POL_OUTPUT,
		RUST_IPV6_ROUTE_TEST_STAGE_ENTRY);
	KUNIT_EXPECT_NULL(test, ip6_pol_route_output(&init_net, table, &fl6,
						     NULL, 0));
	failures++;

	ipv6_route_test_flow_init(&fl6);
	rust_ipv6_route_lookup_test_fail_next(
		RUST_IPV6_ROUTE_TEST_ENTRY_OUTPUT_FLAGS,
		RUST_IPV6_ROUTE_TEST_STAGE_ENTRY);
	KUNIT_EXPECT_NULL(test,
			  ip6_route_output_flags(&init_net, NULL, &fl6, 0));
	failures++;

	rt = ip6_dst_alloc(&init_net, dev, 0);
	KUNIT_ASSERT_NOT_NULL(test, rt);
	rust_ipv6_route_lookup_test_fail_next(
		RUST_IPV6_ROUTE_TEST_ENTRY_PMTU_INTERNAL,
		RUST_IPV6_ROUTE_TEST_STAGE_ENTRY);
	__ip6_rt_update_pmtu(&rt->dst, NULL, NULL, 1500, false);
	failures++;
	dst_release(&rt->dst);

	rust_ipv6_route_lookup_test_fail_next(
		RUST_IPV6_ROUTE_TEST_ENTRY_UPDATE_PMTU,
		RUST_IPV6_ROUTE_TEST_STAGE_ENTRY);
	ip6_update_pmtu(skb, &init_net, htons(65535), 0, 0, current_uid());
	failures++;

	rust_ipv6_route_lookup_test_fail_next(
		RUST_IPV6_ROUTE_TEST_ENTRY_REDIRECT,
		RUST_IPV6_ROUTE_TEST_STAGE_ENTRY);
	ip6_redirect(skb, &init_net, 0, 0, current_uid());
	failures++;

	KUNIT_EXPECT_EQ(test, failures,
			rust_ipv6_route_lookup_test_failure_count());

	ipv6_route_test_flow_init(&fl6);
	dst = ip6_route_lookup(&init_net, &fl6, NULL, 0);
	KUNIT_ASSERT_NOT_NULL(test, dst);
	dst_release(dst);
	ip6_route_input(skb);
	KUNIT_EXPECT_NOT_NULL(test, skb_dst(skb));
	rust_ipv6_route_lookup_test_reset();
}

static void ipv6_route_test_rust_trace(struct kunit *test)
{
	struct net_device *dev = ipv6_route_test_dev(test);
	struct flowi6 fl6;
	struct dst_entry *dst;
	struct rt6_info *rt;

	ipv6_route_test_capture_init();
	rt = ip6_dst_alloc(&init_net, dev, 0);
	KUNIT_ASSERT_NOT_NULL(test, rt);
	KUNIT_EXPECT_EQ(test, 1,
			rust_ipv6_route_lookup_test_count(
				RUST_IPV6_ROUTE_TEST_ENTRY_ALLOC,
				RUST_IPV6_ROUTE_TEST_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test, RUST_IPV6_ROUTE_TEST_TRACE_ALLOC,
			rust_ipv6_route_lookup_test_trace_at(0));
	KUNIT_EXPECT_EQ(test, RUST_IPV6_ROUTE_TEST_TRACE_ALLOC_DONE,
			rust_ipv6_route_lookup_test_trace_at(1));
	dst_release(&rt->dst);

	rust_ipv6_route_lookup_test_reset();
	rust_ipv6_route_lookup_test_scope(true);
	rust_ipv6_route_lookup_test_capture(true);
	ipv6_route_test_flow_init(&fl6);
	dst = ip6_route_output_flags(&init_net, NULL, &fl6, 0);
	KUNIT_ASSERT_NOT_NULL(test, dst);
	KUNIT_EXPECT_TRUE(test, rust_ipv6_route_lookup_test_trace_count() >= 5);
	KUNIT_EXPECT_EQ(test, 1,
			rust_ipv6_route_lookup_test_count(
				RUST_IPV6_ROUTE_TEST_ENTRY_OUTPUT_FLAGS,
				RUST_IPV6_ROUTE_TEST_STAGE_COMPLETE));
	dst_release(dst);
	rust_ipv6_route_lookup_test_reset();
}
#endif

static struct kunit_case ipv6_route_lookup_test_cases[] = {
	KUNIT_CASE(ipv6_route_test_alloc_state),
	KUNIT_CASE(ipv6_route_test_lookup),
	KUNIT_CASE(ipv6_route_test_input_and_exceptions),
	KUNIT_CASE(ipv6_route_test_concurrent),
#ifdef CONFIG_RUST_IPV6_ROUTE_LOOKUP_STATE
	KUNIT_CASE(ipv6_route_test_failure_recovery),
	KUNIT_CASE(ipv6_route_test_rust_trace),
#endif
	{}
};

static struct kunit_suite ipv6_route_lookup_test_suite = {
	.name = "ipv6_route_lookup_state",
	.test_cases = ipv6_route_lookup_test_cases,
};

kunit_test_suite(ipv6_route_lookup_test_suite);

MODULE_DESCRIPTION("KUnit tests for IPv6 route lookup state");
MODULE_LICENSE("GPL");
