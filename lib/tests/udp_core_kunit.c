// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/etherdevice.h>
#include <linux/in.h>
#include <linux/kthread.h>
#include <linux/net.h>
#include <linux/rtnetlink.h>
#include <linux/udp-core-rust.h>
#include <net/inet_common.h>
#include <net/ip.h>
#include <net/net_namespace.h>
#include <net/route.h>
#include <net/sock.h>
#include <net/udp.h>

#define UDP_CORE_WORKERS		4
#define UDP_CORE_ITERATIONS		128
#define UDP_CORE_TIMEOUT_MS		1000
#define UDP_CORE_PAYLOAD		"udp-core-kunit"

struct udp_core_fixture {
	struct socket *first;
	struct socket *second;
};

struct udp_core_worker {
	struct completion done;
	struct sock *target;
	__be32 local;
	__be16 port;
	unsigned int errors;
};

static void udp_core_release_socket(void *data)
{
	struct socket *socket = data;

	sock_release(socket);
}

static struct socket *udp_core_socket(struct kunit *test)
{
	struct socket *socket;
	int ret;

	ret = sock_create_kern(&init_net, AF_INET, SOCK_DGRAM,
			       IPPROTO_UDP, &socket);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, udp_core_release_socket, socket));
	return socket;
}

static int udp_core_bind_port(struct sock *sk, unsigned short port)
{
	unsigned int null_hash;
	int ret;

	null_hash = ipv4_portaddr_hash(sock_net(sk), htonl(INADDR_ANY), port);
	lock_sock(sk);
	ret = udp_lib_get_port(sk, port, null_hash);
	release_sock(sk);
	return ret;
}

static void udp_core_port_allocation(struct kunit *test)
{
	struct udp_core_fixture *fixture;
	unsigned short port;
	int low, high;
	int ret;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	fixture->first = udp_core_socket(test);
	fixture->second = udp_core_socket(test);

	ret = udp_core_bind_port(fixture->first->sk, 0);
	KUNIT_ASSERT_EQ(test, 0, ret);
	port = inet_sk(fixture->first->sk)->inet_num;
	KUNIT_EXPECT_NE(test, 0, port);
	inet_sk_get_local_port_range(fixture->first->sk, &low, &high);
	KUNIT_EXPECT_GE(test, port, low);
	KUNIT_EXPECT_LE(test, port, high);

	ret = udp_core_bind_port(fixture->second->sk, port);
	KUNIT_EXPECT_EQ(test, -EADDRINUSE, ret);

	lock_sock(fixture->first->sk);
	udp_lib_unhash(fixture->first->sk);
	release_sock(fixture->first->sk);
	ret = udp_core_bind_port(fixture->second->sk, port);
	KUNIT_EXPECT_EQ(test, 0, ret);
}

static void udp_core_lookup(struct kunit *test)
{
	struct sockaddr_in address = {
		.sin_family = AF_INET,
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct socket *socket;
	struct sock *lookup;

	socket = udp_core_socket(test);
	KUNIT_ASSERT_EQ(test, 0,
			kernel_bind(socket, (struct sockaddr_unsized *)&address,
				    sizeof(address)));
	KUNIT_ASSERT_EQ(test, sizeof(address),
			kernel_getsockname(socket, (struct sockaddr *)&address));
	KUNIT_ASSERT_NE(test, 0, address.sin_port);

	rcu_read_lock();
	lookup = __udp4_lib_lookup(&init_net, htonl(0x7f000002),
				   htons(40000), htonl(0x7f000001),
				   address.sin_port, 0, 0, NULL);
	KUNIT_EXPECT_PTR_EQ(test, socket->sk, lookup);
#if IS_ENABLED(CONFIG_NF_TPROXY_IPV4) || IS_ENABLED(CONFIG_NF_SOCKET_IPV4)
	lookup = udp4_lib_lookup(&init_net, htonl(0x7f000002),
				 htons(40000), htonl(0x7f000001),
				 address.sin_port, 0);
	KUNIT_EXPECT_PTR_EQ(test, socket->sk, lookup);
	if (lookup)
		sock_put(lookup);
#endif
	rcu_read_unlock();
}

static struct sk_buff *udp_core_test_skb(void)
{
	struct sk_buff *skb;

	skb = alloc_skb(64, GFP_KERNEL);
	if (!skb)
		return NULL;
	skb_put_zero(skb, 64);
	skb->protocol = htons(ETH_P_IP);
	return skb;
}

static void udp_core_enqueue_receive(struct kunit *test)
{
	struct socket *socket;
	struct sk_buff *skb;
	struct sk_buff *received;
	int off = 0;
	int error = 0;
	int ret;

	socket = udp_core_socket(test);
	skb = udp_core_test_skb();
	KUNIT_ASSERT_NOT_NULL(test, skb);

	ret = __udp_enqueue_schedule_skb(socket->sk, skb);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_GT(test, atomic_read(&socket->sk->sk_rmem_alloc), 0);

	received = __skb_recv_udp(socket->sk, MSG_DONTWAIT, &off, &error);
	KUNIT_ASSERT_NOT_NULL(test, received);
	KUNIT_EXPECT_EQ(test, 64, received->len);
	kfree_skb(received);
}

static void udp_core_receive_limit(struct kunit *test)
{
#ifdef CONFIG_RUST_UDP_CORE
	struct udp_prod_queue *queue;
#endif
	struct socket *socket;
	struct sk_buff *first;
	struct sk_buff *second;
	int ret;

	socket = udp_core_socket(test);
	first = udp_core_test_skb();
	second = udp_core_test_skb();
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);

	ret = __udp_enqueue_schedule_skb(socket->sk, first);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_GT(test, atomic_read(&socket->sk->sk_rmem_alloc), 0);
#ifdef CONFIG_RUST_UDP_CORE
	queue = rust_helper_udp_prod_queue(socket->sk);
	KUNIT_EXPECT_EQ(test, 0, rust_helper_udp_prod_rmem(queue));
#endif
	WRITE_ONCE(socket->sk->sk_rcvbuf, 1);
	ret = __udp_enqueue_schedule_skb(socket->sk, second);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
}

#ifdef CONFIG_RUST_UDP_CORE
static void udp_core_enqueue_failure(struct kunit *test)
{
	struct socket *socket;
	struct sk_buff *skb;
	int ret;

	socket = udp_core_socket(test);
	skb = udp_core_test_skb();
	KUNIT_ASSERT_NOT_NULL(test, skb);

	rust_udp_test_reset();
	rust_udp_test_fail_next(RUST_UDP_TEST_FAIL_ENQUEUE);
	ret = __udp_enqueue_schedule_skb(socket->sk, skb);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1, rust_udp_test_failure_count());
	rust_udp_test_reset();
	kfree_skb(skb);
}
#endif

static void udp_core_destruction(struct kunit *test)
{
	struct socket *socket;
	struct sk_buff *skb;
	int ret;

	ret = sock_create_kern(&init_net, AF_INET, SOCK_DGRAM,
			       IPPROTO_UDP, &socket);
	KUNIT_ASSERT_EQ(test, 0, ret);
	skb = udp_core_test_skb();
	KUNIT_ASSERT_NOT_NULL(test, skb);
	ret = __udp_enqueue_schedule_skb(socket->sk, skb);
	if (ret)
		kfree_skb(skb);
	sock_release(socket);
	KUNIT_EXPECT_EQ(test, 0, ret);
}

static struct sk_buff *udp_core_ipv4_skb(struct net_device *dev, __be16 dport)
{
	unsigned int payload_len = sizeof(UDP_CORE_PAYLOAD);
	unsigned int packet_len;
	struct sk_buff *skb;
	struct udphdr *uh;
	struct iphdr *iph;

	packet_len = sizeof(*iph) + sizeof(*uh) + payload_len;
	skb = alloc_skb(LL_MAX_HEADER + packet_len, GFP_KERNEL);
	if (!skb)
		return NULL;

	skb_reserve(skb, LL_MAX_HEADER);
	skb_reset_network_header(skb);
	iph = skb_put(skb, sizeof(*iph));
	memset(iph, 0, sizeof(*iph));
	iph->version = 4;
	iph->ihl = sizeof(*iph) / sizeof(u32);
	iph->ttl = IPDEFTTL;
	iph->protocol = IPPROTO_UDP;
	iph->saddr = htonl(INADDR_LOOPBACK);
	iph->daddr = htonl(INADDR_LOOPBACK);
	iph->tot_len = htons(packet_len);
	iph->check = ip_fast_csum((unsigned char *)iph, iph->ihl);

	skb_set_transport_header(skb, sizeof(*iph));
	uh = skb_put(skb, sizeof(*uh));
	memset(uh, 0, sizeof(*uh));
	uh->source = htons(40000);
	uh->dest = dport;
	uh->len = htons(sizeof(*uh) + payload_len);
	skb_put_data(skb, UDP_CORE_PAYLOAD, payload_len);

	skb->dev = dev;
	skb->skb_iif = dev->ifindex;
	skb->protocol = htons(ETH_P_IP);
	skb->pkt_type = PACKET_HOST;
	return skb;
}

static void udp_core_ipv4_delivery(struct kunit *test)
{
	struct sockaddr_in address = {
		.sin_family = AF_INET,
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct flowi4 flow = {
		.daddr = htonl(INADDR_LOOPBACK),
		.saddr = htonl(INADDR_LOOPBACK),
		.flowi4_proto = IPPROTO_UDP,
	};
	struct sk_buff *skb;
	struct rtable *rt;
	struct socket *socket;
	struct kvec vec;
	struct msghdr msg;
	char buffer[32] = {};
	int ret;

#ifdef CONFIG_RUST_UDP_CORE
	rust_udp_test_reset();
#endif
	rtnl_lock();
	if (init_net.loopback_dev->flags & IFF_UP)
		dev_close(init_net.loopback_dev);
	ret = dev_open(init_net.loopback_dev, NULL);
	rtnl_unlock();
	KUNIT_ASSERT_EQ(test, 0, ret);
	socket = udp_core_socket(test);
	KUNIT_ASSERT_EQ(test, 0,
			kernel_bind(socket, (struct sockaddr_unsized *)&address,
				    sizeof(address)));
	KUNIT_ASSERT_EQ(test, sizeof(address),
			kernel_getsockname(socket, (struct sockaddr *)&address));
	skb = udp_core_ipv4_skb(init_net.loopback_dev, address.sin_port);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	rt = ip_route_output_key(&init_net, &flow);
	if (IS_ERR(rt)) {
		kfree_skb(skb);
		KUNIT_FAIL(test, "IPv4 output route failed: %ld", PTR_ERR(rt));
		return;
	}
	skb_dst_set(skb, &rt->dst);
	__skb_pull(skb, ip_hdr(skb)->ihl * sizeof(u32));
	rcu_read_lock();
	ip_protocol_deliver_rcu(&init_net, skb, IPPROTO_UDP);
	rcu_read_unlock();
#ifdef CONFIG_RUST_UDP_CORE
	KUNIT_EXPECT_GE(test, rust_udp_test_event_count(RUST_UDP_EVENT_RCV), 1);
	KUNIT_EXPECT_EQ(test, 0,
			rust_udp_test_event_count(RUST_UDP_EVENT_NO_HEADER));
	KUNIT_EXPECT_EQ(test, 0,
			rust_udp_test_event_count(RUST_UDP_EVENT_SHORT));
	KUNIT_EXPECT_EQ(test, 0,
			rust_udp_test_event_count(RUST_UDP_EVENT_CSUM));
	KUNIT_EXPECT_EQ(test, 0,
			rust_udp_test_event_count(RUST_UDP_EVENT_MCAST));
	KUNIT_EXPECT_EQ(test, 0,
			rust_udp_test_event_count(RUST_UDP_EVENT_NO_SOCKET));
	KUNIT_EXPECT_GE(test,
			rust_udp_test_event_count(RUST_UDP_EVENT_QUEUED), 1);
	KUNIT_EXPECT_GE(test,
			rust_udp_test_event_count(RUST_UDP_EVENT_STOLEN) +
			rust_udp_test_event_count(RUST_UDP_EVENT_LOOKUP), 1);
#endif
	vec.iov_base = buffer;
	vec.iov_len = sizeof(buffer);
	memset(&msg, 0, sizeof(msg));
	ret = kernel_recvmsg(socket, &msg, &vec, 1, sizeof(buffer), MSG_DONTWAIT);
	KUNIT_ASSERT_EQ(test, sizeof(UDP_CORE_PAYLOAD), ret);
	KUNIT_EXPECT_MEMEQ(test, buffer, UDP_CORE_PAYLOAD, ret);
}

static int udp_core_lookup_worker(void *data)
{
	struct udp_core_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < UDP_CORE_ITERATIONS; iteration++) {
		struct sock *lookup;

		rcu_read_lock();
		lookup = __udp4_lib_lookup(&init_net, htonl(0x7f000002),
					   htons(40000), worker->local,
					   worker->port, 0, 0, NULL);
		if (lookup != worker->target)
			worker->errors++;
		rcu_read_unlock();
		cond_resched();
	}
	complete(&worker->done);
	return 0;
}

static void udp_core_concurrent_lookup(struct kunit *test)
{
	struct sockaddr_in address = {
		.sin_family = AF_INET,
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct udp_core_worker workers[UDP_CORE_WORKERS] = {};
	struct task_struct *tasks[UDP_CORE_WORKERS] = {};
	struct socket *socket;
	bool timed_out = false;
	unsigned int index;
	int ret;

	socket = udp_core_socket(test);
	KUNIT_ASSERT_EQ(test, 0,
			kernel_bind(socket, (struct sockaddr_unsized *)&address,
				    sizeof(address)));
	KUNIT_ASSERT_EQ(test, sizeof(address),
			kernel_getsockname(socket, (struct sockaddr *)&address));
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		workers[index].target = socket->sk;
		workers[index].local = address.sin_addr.s_addr;
		workers[index].port = address.sin_port;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(udp_core_lookup_worker,
					   &workers[index], "udp-core-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 UDP_CORE_TIMEOUT_MS * HZ / 1000))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		ret = kthread_stop_put(tasks[index]);
		KUNIT_EXPECT_EQ(test, 0, ret);
		KUNIT_EXPECT_EQ(test, 0, workers[index].errors);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case udp_core_test_cases[] = {
	KUNIT_CASE(udp_core_port_allocation),
	KUNIT_CASE(udp_core_lookup),
	KUNIT_CASE(udp_core_enqueue_receive),
	KUNIT_CASE(udp_core_receive_limit),
#ifdef CONFIG_RUST_UDP_CORE
	KUNIT_CASE(udp_core_enqueue_failure),
#endif
	KUNIT_CASE(udp_core_destruction),
	KUNIT_CASE(udp_core_ipv4_delivery),
	KUNIT_CASE(udp_core_concurrent_lookup),
	{}
};

static struct kunit_suite udp_core_test_suite = {
	.name = "udp_core",
	.test_cases = udp_core_test_cases,
};

kunit_test_suite(udp_core_test_suite);
