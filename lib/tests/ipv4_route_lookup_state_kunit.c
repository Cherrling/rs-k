// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/etherdevice.h>
#include <linux/icmp.h>
#include <linux/if_ether.h>
#include <linux/in.h>
#include <linux/ip.h>
#include <linux/ipv4-route-lookup-state-rust.h>
#include <linux/kthread.h>
#include <linux/limits.h>
#include <linux/netdevice.h>
#include <linux/skbuff.h>
#include <net/flow.h>
#include <net/ip.h>
#include <net/net_namespace.h>
#include <net/route.h>

#define IPV4_ROUTE_TEST_WORKERS 4
#define IPV4_ROUTE_TEST_ROUNDS 128
#define IPV4_ROUTE_TEST_TIMEOUT (5 * HZ)

struct ipv4_route_test_context {
	struct net_device *dev;
	struct completion started;
	struct completion done;
	atomic_t stop;
	atomic_t iterations;
	atomic_t errors;
};

static struct net_device *ipv4_route_test_dev(struct kunit *test)
{
	struct net_device *dev = init_net.loopback_dev;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	return dev;
}

static void ipv4_route_test_flow_init(struct flowi4 *fl4, u8 protocol)
{
	memset(fl4, 0, sizeof(*fl4));
	fl4->flowi4_dscp = 0;
	fl4->flowi4_scope = RT_SCOPE_UNIVERSE;
	fl4->flowi4_proto = protocol;
}

static struct sk_buff *ipv4_route_test_skb(struct kunit *test,
					   struct net_device *dev)
{
	struct sk_buff *skb;
	struct iphdr *iph;
	struct icmphdr *icmp;

	skb = alloc_skb(128, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	skb_reserve(skb, NET_SKB_PAD);
	iph = skb_put(skb, sizeof(*iph));
	icmp = skb_put(skb, sizeof(*icmp));
	memset(iph, 0, sizeof(*iph));
	memset(icmp, 0, sizeof(*icmp));
	skb_reset_network_header(skb);
	skb_set_transport_header(skb, sizeof(*iph));

	iph->version = 4;
	iph->ihl = 5;
	iph->ttl = 64;
	iph->protocol = IPPROTO_UDP;
	icmp->type = ICMP_REDIRECT;
	icmp->code = 0;
	skb->dev = dev;
	skb->protocol = htons(ETH_P_IP);
	return skb;
}

static void ipv4_route_test_abort_skb(void *data)
{
	kfree_skb(data);
}

static void ipv4_route_test_alloc_state(struct kunit *test)
{
	struct net_device *dev = ipv4_route_test_dev(test);
	struct rtable *rt;

	rt = rt_dst_alloc(dev, 0, RTN_UNICAST, false);
	KUNIT_ASSERT_NOT_NULL(test, rt);
	KUNIT_EXPECT_EQ(test, rt_genid_ipv4(dev_net(dev)), rt->rt_genid);
	KUNIT_EXPECT_EQ(test, 0U, rt->rt_flags);
	KUNIT_EXPECT_EQ(test, RTN_UNICAST, rt->rt_type);
	KUNIT_EXPECT_EQ(test, 0, rt->rt_is_input);
	KUNIT_EXPECT_EQ(test, 0, rt->rt_iif);
	KUNIT_EXPECT_EQ(test, 0U, (u32)rt->rt_pmtu);
	KUNIT_EXPECT_EQ(test, 0U, (u32)rt->rt_mtu_locked);
	KUNIT_EXPECT_NOT_NULL(test, rt->dst.output);
	dst_release(&rt->dst);

	rt = rt_dst_alloc(dev, RTCF_LOCAL, RTN_LOCAL, true);
	KUNIT_ASSERT_NOT_NULL(test, rt);
	KUNIT_EXPECT_TRUE(test, rt->rt_flags & RTCF_LOCAL);
	KUNIT_EXPECT_EQ(test, RTN_LOCAL, rt->rt_type);
	KUNIT_EXPECT_NOT_NULL(test, rt->dst.input);
	KUNIT_EXPECT_TRUE(test, rt->dst.flags & DST_NOXFRM);
	dst_release(&rt->dst);
}

static void ipv4_route_test_output_lookup(struct kunit *test)
{
	struct flowi4 fl4;
	struct rtable *rt;

	ipv4_route_test_flow_init(&fl4, IPPROTO_UDP);
	rt = ip_route_output_key_hash(&init_net, &fl4, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rt));
	KUNIT_EXPECT_EQ(test, LOOPBACK_IFINDEX, fl4.flowi4_iif);
	KUNIT_EXPECT_EQ(test, 0, rt->rt_is_input);
	ip_rt_put(rt);

	memset(&fl4, 0, sizeof(fl4));
	fl4.saddr = htonl(0xe0000001U);
	rt = ip_route_output_key_hash(&init_net, &fl4, NULL);
	KUNIT_ASSERT_TRUE(test, IS_ERR(rt));
	KUNIT_EXPECT_EQ(test, -EINVAL, PTR_ERR(rt));

	memset(&fl4, 0, sizeof(fl4));
	fl4.daddr = 0;
	fl4.flowi4_oif = INT_MAX;
	rt = ip_route_output_key_hash(&init_net, &fl4, NULL);
	KUNIT_ASSERT_TRUE(test, IS_ERR(rt));
	KUNIT_EXPECT_EQ(test, -ENODEV, PTR_ERR(rt));
}

static void ipv4_route_test_flow_and_exceptions(struct kunit *test)
{
	struct net_device *dev = ipv4_route_test_dev(test);
	struct sk_buff *skb;
	struct flowi4 fl4;
	struct rtable *rt;

	ipv4_route_test_flow_init(&fl4, IPPROTO_UDP);
	rt = ip_route_output_flow(&init_net, &fl4, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rt));
	KUNIT_EXPECT_EQ(test, dev->ifindex, fl4.flowi4_oif);
	ip_rt_put(rt);

	skb = ipv4_route_test_skb(test, dev);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action_or_reset(
				test, ipv4_route_test_abort_skb, skb));
	ipv4_update_pmtu(skb, &init_net, 65536, 0, IPPROTO_UDP);
	ipv4_redirect(skb, &init_net, 0, IPPROTO_UDP);
}

static int ipv4_route_test_worker(void *data)
{
	struct ipv4_route_test_context *context = data;
	struct net_device *dev = context->dev;
	unsigned int count = 0;

	complete(&context->started);
	while (!atomic_read(&context->stop)) {
		struct flowi4 fl4;
		struct rtable *route;
		struct rtable *allocated;

		ipv4_route_test_flow_init(&fl4, IPPROTO_UDP);
		route = ip_route_output_flow(&init_net, &fl4, NULL);
		if (IS_ERR(route)) {
			atomic_inc(&context->errors);
		} else {
			if (route->rt_is_input || !route->dst.output)
				atomic_inc(&context->errors);
			ip_rt_put(route);
		}

		allocated = rt_dst_alloc(dev, 0, RTN_UNICAST, false);
		if (!allocated) {
			atomic_inc(&context->errors);
		} else {
			if (allocated->rt_type != RTN_UNICAST ||
			    allocated->rt_is_input || !allocated->dst.output)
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

static void ipv4_route_test_concurrent(struct kunit *test)
{
	struct ipv4_route_test_context contexts[IPV4_ROUTE_TEST_WORKERS] = {};
	struct task_struct *tasks[IPV4_ROUTE_TEST_WORKERS] = {};
	struct net_device *dev = ipv4_route_test_dev(test);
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
		tasks[index] = kthread_run(ipv4_route_test_worker,
					   &contexts[index],
					   "ipv4-route-worker-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(contexts); index++)
		if (!wait_for_completion_timeout(&contexts[index].started,
						 timeout))
			timed_out = true;

	while (true) {
		bool complete = true;

		for (index = 0; index < ARRAY_SIZE(contexts); index++)
			complete &= atomic_read(&contexts[index].iterations) >=
				    IPV4_ROUTE_TEST_ROUNDS;
		if (complete)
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
				IPV4_ROUTE_TEST_ROUNDS);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&contexts[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_IPV4_ROUTE_LOOKUP_STATE
static void ipv4_route_test_capture_init(void)
{
	rust_ipv4_route_lookup_test_reset();
	rust_ipv4_route_lookup_test_scope(true);
	rust_ipv4_route_lookup_test_capture(true);
}

static bool ipv4_route_test_trace_contains(u32 code)
{
	u32 count = rust_ipv4_route_lookup_test_trace_count();
	u32 index;

	for (index = 0; index < count; index++)
		if (rust_ipv4_route_lookup_test_trace_at(index) == code)
			return true;
	return false;
}

static void ipv4_route_test_failure_recovery(struct kunit *test)
{
	struct net_device *dev = ipv4_route_test_dev(test);
	struct fib_result res = {};
	struct flowi4 fl4 = {};
	struct rtable *rt;
	struct sk_buff *skb;
	unsigned int failures = 0;

	ipv4_route_test_capture_init();

	rust_ipv4_route_lookup_test_fail_next(RUST_IPV4_ROUTE_TEST_ENTRY_ALLOC,
					      RUST_IPV4_ROUTE_TEST_STAGE_ENTRY);
	KUNIT_EXPECT_NULL(test, rt_dst_alloc(dev, 0, RTN_UNICAST, false));
	failures++;

	rust_ipv4_route_lookup_test_fail_next(
		RUST_IPV4_ROUTE_TEST_ENTRY_ALLOC,
		RUST_IPV4_ROUTE_TEST_STAGE_PROGRESS);
	KUNIT_EXPECT_NULL(test, rt_dst_alloc(dev, 0, RTN_UNICAST, false));
	failures++;
	rt = rt_dst_alloc(dev, 0, RTN_UNICAST, false);
	KUNIT_ASSERT_NOT_NULL(test, rt);
	dst_release(&rt->dst);

	res.type = RTN_BROADCAST;
	fl4.daddr = htonl(INADDR_BROADCAST);
	fl4.saddr = htonl(INADDR_LOOPBACK);
	fl4.flowi4_scope = RT_SCOPE_UNIVERSE;
	rust_ipv4_route_lookup_test_fail_next(
		RUST_IPV4_ROUTE_TEST_ENTRY_MKROUTE,
		RUST_IPV4_ROUTE_TEST_STAGE_ENTRY);
	rcu_read_lock();
	rt = __mkroute_output(&res, &fl4, 0, dev, 0);
	KUNIT_EXPECT_TRUE(test, IS_ERR(rt));
	failures++;
	rt = __mkroute_output(&res, &fl4, 0, dev, 0);
	rcu_read_unlock();
	KUNIT_ASSERT_FALSE(test, IS_ERR(rt));
	ip_rt_put(rt);

	rust_ipv4_route_lookup_test_fail_next(
		RUST_IPV4_ROUTE_TEST_ENTRY_HASH_RCU,
		RUST_IPV4_ROUTE_TEST_STAGE_ENTRY);
	memset(&res, 0, sizeof(res));
	memset(&fl4, 0, sizeof(fl4));
	fl4.daddr = 0;
	rcu_read_lock();
	rt = ip_route_output_key_hash_rcu(&init_net, &fl4, &res, NULL);
	rcu_read_unlock();
	KUNIT_EXPECT_TRUE(test, IS_ERR(rt));
	failures++;

	rust_ipv4_route_lookup_test_fail_next(RUST_IPV4_ROUTE_TEST_ENTRY_HASH,
					      RUST_IPV4_ROUTE_TEST_STAGE_ENTRY);
	memset(&fl4, 0, sizeof(fl4));
	fl4.daddr = 0;
	rt = ip_route_output_key_hash(&init_net, &fl4, NULL);
	KUNIT_EXPECT_TRUE(test, IS_ERR(rt));
	failures++;

	rust_ipv4_route_lookup_test_fail_next(RUST_IPV4_ROUTE_TEST_ENTRY_FLOW,
					      RUST_IPV4_ROUTE_TEST_STAGE_ENTRY);
	memset(&fl4, 0, sizeof(fl4));
	fl4.daddr = 0;
	rt = ip_route_output_flow(&init_net, &fl4, NULL);
	KUNIT_EXPECT_TRUE(test, IS_ERR(rt));
	failures++;

	skb = ipv4_route_test_skb(test, dev);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action_or_reset(
				test, ipv4_route_test_abort_skb, skb));
	rust_ipv4_route_lookup_test_fail_next(
		RUST_IPV4_ROUTE_TEST_ENTRY_UPDATE_PMTU,
		RUST_IPV4_ROUTE_TEST_STAGE_ENTRY);
	ipv4_update_pmtu(skb, &init_net, 65536, 0, IPPROTO_UDP);
	failures++;

	rust_ipv4_route_lookup_test_fail_next(RUST_IPV4_ROUTE_TEST_ENTRY_PMTU,
					      RUST_IPV4_ROUTE_TEST_STAGE_ENTRY);
	memset(&fl4, 0, sizeof(fl4));
	fl4.daddr = 0;
	fl4.saddr = 0;
	rt = ip_route_output_key_hash(&init_net, &fl4, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rt));
	__ip_rt_update_pmtu(rt, &fl4, 65536);
	ip_rt_put(rt);
	failures++;

	rust_ipv4_route_lookup_test_fail_next(
		RUST_IPV4_ROUTE_TEST_ENTRY_REDIRECT,
		RUST_IPV4_ROUTE_TEST_STAGE_ENTRY);
	ipv4_redirect(skb, &init_net, 0, IPPROTO_UDP);
	failures++;

	KUNIT_EXPECT_EQ(test, failures,
			rust_ipv4_route_lookup_test_failure_count());
	rust_ipv4_route_lookup_test_reset();
}

static void ipv4_route_test_rust_trace(struct kunit *test)
{
	struct net_device *dev = ipv4_route_test_dev(test);
	struct flowi4 fl4;
	struct rtable *rt;

	ipv4_route_test_capture_init();
	rt = rt_dst_alloc(dev, RTCF_LOCAL, RTN_LOCAL, false);
	KUNIT_ASSERT_NOT_NULL(test, rt);
	KUNIT_EXPECT_EQ(test, 1,
			rust_ipv4_route_lookup_test_count(
				RUST_IPV4_ROUTE_TEST_ENTRY_ALLOC,
				RUST_IPV4_ROUTE_TEST_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1,
			rust_ipv4_route_lookup_test_count(
				RUST_IPV4_ROUTE_TEST_ENTRY_ALLOC,
				RUST_IPV4_ROUTE_TEST_STAGE_PROGRESS));
	KUNIT_EXPECT_EQ(test, 1,
			rust_ipv4_route_lookup_test_count(
				RUST_IPV4_ROUTE_TEST_ENTRY_ALLOC,
				RUST_IPV4_ROUTE_TEST_STAGE_COMPLETE));
	KUNIT_EXPECT_TRUE(test, rust_ipv4_route_lookup_test_trace_count() >= 2);
	KUNIT_EXPECT_EQ(test, RUST_IPV4_ROUTE_TEST_TRACE_ALLOC,
			rust_ipv4_route_lookup_test_trace_at(0));
	KUNIT_EXPECT_EQ(test, RUST_IPV4_ROUTE_TEST_TRACE_ALLOC_DONE,
			rust_ipv4_route_lookup_test_trace_at(1));
	dst_release(&rt->dst);

	rust_ipv4_route_lookup_test_reset();
	rust_ipv4_route_lookup_test_scope(true);
	rust_ipv4_route_lookup_test_capture(true);
	ipv4_route_test_flow_init(&fl4, IPPROTO_UDP);
	rt = ip_route_output_flow(&init_net, &fl4, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rt));
	ip_rt_put(rt);
	KUNIT_EXPECT_TRUE(test, ipv4_route_test_trace_contains(
					RUST_IPV4_ROUTE_TEST_TRACE_RCU_LOCK));
	KUNIT_EXPECT_TRUE(test, ipv4_route_test_trace_contains(
					RUST_IPV4_ROUTE_TEST_TRACE_RCU_UNLOCK));
	KUNIT_EXPECT_TRUE(test,
			  ipv4_route_test_trace_contains(
				  RUST_IPV4_ROUTE_TEST_TRACE_ROUTE_CHECK));
	KUNIT_EXPECT_TRUE(test, ipv4_route_test_trace_contains(
					RUST_IPV4_ROUTE_TEST_TRACE_FLOW_OIF));
	KUNIT_EXPECT_TRUE(test, ipv4_route_test_trace_contains(
					RUST_IPV4_ROUTE_TEST_TRACE_XFRM));
	KUNIT_EXPECT_EQ(test, 1,
			rust_ipv4_route_lookup_test_count(
				RUST_IPV4_ROUTE_TEST_ENTRY_FLOW,
				RUST_IPV4_ROUTE_TEST_STAGE_COMPLETE));
	rust_ipv4_route_lookup_test_reset();
}
#endif

static struct kunit_case ipv4_route_lookup_test_cases[] = {
	KUNIT_CASE(ipv4_route_test_alloc_state),
	KUNIT_CASE(ipv4_route_test_output_lookup),
	KUNIT_CASE(ipv4_route_test_flow_and_exceptions),
	KUNIT_CASE(ipv4_route_test_concurrent),
#ifdef CONFIG_RUST_IPV4_ROUTE_LOOKUP_STATE
	KUNIT_CASE(ipv4_route_test_failure_recovery),
	KUNIT_CASE(ipv4_route_test_rust_trace),
#endif
	{}
};

static struct kunit_suite ipv4_route_lookup_test_suite = {
	.name = "ipv4_route_lookup_state",
	.test_cases = ipv4_route_lookup_test_cases,
};

kunit_test_suite(ipv4_route_lookup_test_suite);

MODULE_DESCRIPTION("KUnit tests for IPv4 route lookup state");
MODULE_LICENSE("GPL");
