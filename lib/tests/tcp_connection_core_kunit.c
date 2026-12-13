// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/etherdevice.h>
#include <linux/in.h>
#include <linux/net.h>
#include <linux/netdevice.h>
#include <linux/rtnetlink.h>
#include <linux/tcp-connection-rust.h>
#include <linux/workqueue.h>
#include <net/inet_common.h>
#include <net/ip.h>
#include <net/route.h>
#include <net/sock.h>
#include <net/tcp.h>

#define TCP_CORE_WORKERS 4
#define TCP_CORE_TIMEOUT_MS 1000

struct tcp_core_worker {
	struct work_struct work;
	struct completion done;
	int error;
};

struct tcp_core_skb {
	struct sk_buff *skb;
	struct rtable *rt;
};

static void tcp_core_release_socket(void *data)
{
	struct socket *socket = data;

	sock_release(socket);
}

static struct socket *tcp_core_socket(struct kunit *test)
{
	struct socket *socket;
	int ret;

	ret = sock_create_kern(&init_net, AF_INET, SOCK_STREAM, IPPROTO_TCP,
			       &socket);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, tcp_core_release_socket,
					 socket));
	return socket;
}

static struct socket *tcp_core_listener(struct kunit *test)
{
	struct sockaddr_in address = {
		.sin_family = AF_INET,
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct socket *socket;

	socket = tcp_core_socket(test);
	KUNIT_ASSERT_EQ(test, 0,
			kernel_bind(socket, (struct sockaddr_unsized *)&address,
				    sizeof(address)));
	KUNIT_ASSERT_EQ(test, 0, kernel_listen(socket, 8));
	return socket;
}

static void tcp_core_release_request(void *data)
{
	struct request_sock *req = data;

	reqsk_free(req);
}

static void tcp_core_release_route(void *data)
{
	struct rtable *rt = data;

	dst_release(&rt->dst);
}

static int tcp_core_connect(struct socket *socket, __be32 address, __be16 port)
{
	struct sockaddr_in peer = {
		.sin_family = AF_INET,
		.sin_port = port,
		.sin_addr.s_addr = address,
	};
	int ret;

	lock_sock(socket->sk);
	ret = tcp_v4_connect(socket->sk, (struct sockaddr_unsized *)&peer,
			     sizeof(peer));
	release_sock(socket->sk);
	return ret;
}

static struct tcp_core_skb tcp_core_rx_skb(__be32 saddr, __be32 daddr,
					   __be16 sport, __be16 dport, bool syn,
					   bool ack, bool bad_checksum)
{
	struct tcp_core_skb result = {};
	struct flowi4 fl4 = {
		.daddr = daddr,
		.saddr = saddr,
		.flowi4_proto = IPPROTO_TCP,
		.fl4_sport = sport,
		.fl4_dport = dport,
	};
	struct tcphdr *th;
	struct iphdr *iph;

	result.skb =
		alloc_skb(MAX_HEADER + sizeof(*iph) + sizeof(*th), GFP_KERNEL);
	if (!result.skb)
		return result;

	skb_reserve(result.skb, MAX_HEADER);
	iph = skb_put(result.skb, sizeof(*iph));
	th = skb_put(result.skb, sizeof(*th));
	memset(iph, 0, sizeof(*iph));
	memset(th, 0, sizeof(*th));

	iph->version = 4;
	iph->ihl = sizeof(*iph) / 4;
	iph->tot_len = htons(sizeof(*iph) + sizeof(*th));
	iph->id = get_random_u16();
	iph->ttl = 64;
	iph->protocol = IPPROTO_TCP;
	iph->saddr = saddr;
	iph->daddr = daddr;
	iph->check = ip_fast_csum(iph, iph->ihl);

	th->source = sport;
	th->dest = dport;
	th->seq = htonl(0x12345678);
	th->ack_seq = htonl(ack ? 0x87654322 : 0);
	th->doff = sizeof(*th) / 4;
	th->syn = syn;
	th->ack = ack;
	th->check = tcp_v4_check(result.skb->len, saddr, daddr,
				 csum_partial(th, result.skb->len, 0));
	TCP_SKB_CB(result.skb)->seq = ntohl(th->seq);
	TCP_SKB_CB(result.skb)->end_seq = TCP_SKB_CB(result.skb)->seq +
					  th->syn + th->fin + result.skb->len -
					  th->doff * 4;
	TCP_SKB_CB(result.skb)->ack_seq = ntohl(th->ack_seq);
	TCP_SKB_CB(result.skb)->tcp_flags = tcp_flags_ntohs(th);
	TCP_SKB_CB(result.skb)->ip_dsfield = ipv4_get_dsfield(iph);
	TCP_SKB_CB(result.skb)->sacked = 0;

	result.skb->protocol = htons(ETH_P_IP);
	result.skb->dev = init_net.loopback_dev;
	result.skb->skb_iif = LOOPBACK_IFINDEX;
	result.skb->pkt_type = PACKET_HOST;

	result.rt = ip_route_output_key(&init_net, &fl4);
	if (IS_ERR(result.rt)) {
		kfree_skb(result.skb);
		result.skb = NULL;
		result.rt = NULL;
		return result;
	}
	skb_dst_set(result.skb, &result.rt->dst);

	if (bad_checksum)
		th->check ^= 0xffff;
	else
		result.skb->ip_summed = CHECKSUM_UNNECESSARY;
	return result;
}

static void tcp_core_lifecycle(struct kunit *test)
{
	struct socket *socket;

	socket = tcp_core_socket(test);
	KUNIT_EXPECT_EQ(test, TCP_CLOSE, socket->sk->sk_state);
	KUNIT_EXPECT_NOT_NULL(test, socket->sk->sk_prot);
}

static void tcp_core_connect_validation(struct kunit *test)
{
	struct sockaddr_in peer = {
		.sin_family = AF_INET,
		.sin_port = htons(65000),
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct socket *socket;
	int ret;

	socket = tcp_core_socket(test);
	lock_sock(socket->sk);
	ret = tcp_v4_connect(socket->sk, (struct sockaddr_unsized *)&peer,
			     sizeof(peer) - 1);
	release_sock(socket->sk);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);

	peer.sin_family = AF_INET6;
	lock_sock(socket->sk);
	ret = tcp_v4_connect(socket->sk, (struct sockaddr_unsized *)&peer,
			     sizeof(peer));
	release_sock(socket->sk);
	KUNIT_EXPECT_EQ(test, -EAFNOSUPPORT, ret);
}

static void tcp_core_connect_success(struct kunit *test)
{
	struct socket *socket;
	int ret;

	socket = tcp_core_socket(test);
	ret = tcp_core_connect(socket, htonl(INADDR_LOOPBACK), htons(65000));
	KUNIT_EXPECT_EQ(test, 0, ret);
}

#ifdef CONFIG_RUST_TCP_CONNECTION_CORE
static void tcp_core_connect_failure(struct kunit *test)
{
	struct socket *socket;
	int ret;

	socket = tcp_core_socket(test);
	rust_tcp_test_reset();
	rust_tcp_test_fail_next(RUST_TCP_FAIL_CONNECT_HASH);
	ret = tcp_core_connect(socket, htonl(INADDR_LOOPBACK), htons(65000));
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, TCP_CLOSE, socket->sk->sk_state);
	KUNIT_EXPECT_EQ(test, 1, rust_tcp_test_failure_count());
	rust_tcp_test_reset();
}

static void tcp_core_connect_stage_failures(struct kunit *test)
{
	const struct {
		unsigned int stage;
		int error;
	} stages[] = {
		{ RUST_TCP_FAIL_CONNECT_ROUTE, -ENOMEM },
		{ RUST_TCP_FAIL_CONNECT_REDIRECT, -ENOMEM },
		{ RUST_TCP_FAIL_CONNECT_FASTOPEN, -EINPROGRESS },
	};
	unsigned int i;

	for (i = 0; i < ARRAY_SIZE(stages); i++) {
		struct socket *socket;
		int ret;

		socket = tcp_core_socket(test);
		rust_tcp_test_reset();
		rust_tcp_test_fail_next(stages[i].stage);
		ret = tcp_core_connect(socket, htonl(INADDR_LOOPBACK),
				       htons(65000));
		KUNIT_EXPECT_EQ(test, stages[i].error, ret);
		KUNIT_EXPECT_EQ(test, TCP_CLOSE, socket->sk->sk_state);
		KUNIT_EXPECT_EQ(test, 1, rust_tcp_test_failure_count());
		rust_tcp_test_reset();
	}
}
#endif

static void tcp_core_request_drop(struct kunit *test)
{
	struct tcp_core_skb packet;
	struct socket *listener;
	int ret;

	listener = tcp_core_listener(test);
	packet = tcp_core_rx_skb(htonl(INADDR_LOOPBACK), htonl(INADDR_LOOPBACK),
				 htons(40000), htons(80), true, false, false);
	KUNIT_ASSERT_NOT_NULL(test, packet.skb);
	packet.rt->rt_flags |= RTCF_MULTICAST;
#ifdef CONFIG_RUST_TCP_CONNECTION_CORE
	rust_tcp_test_reset();
#endif
	ret = tcp_v4_conn_request(listener->sk, packet.skb);
	KUNIT_EXPECT_EQ(test, 0, ret);
#ifdef CONFIG_RUST_TCP_CONNECTION_CORE
	KUNIT_EXPECT_EQ(test, 1,
			rust_tcp_test_event_count(RUST_TCP_EVENT_REQUEST_DROP));
	rust_tcp_test_reset();
#endif
	kfree_skb(packet.skb);
}

#if defined(CONFIG_RUST_TCP_CONNECTION_CORE) && !IS_ENABLED(CONFIG_KASAN)
static void tcp_core_listen_dispatch(struct kunit *test)
{
	struct tcp_core_skb packet;
	struct socket *listener;
	int ret;

	listener = tcp_core_listener(test);
	packet = tcp_core_rx_skb(htonl(0x7f000002), htonl(INADDR_LOOPBACK),
				 htons(40000),
				 inet_sk(listener->sk)->inet_sport, true, false,
				 false);
	KUNIT_ASSERT_NOT_NULL(test, packet.skb);
	skb_reset_network_header(packet.skb);
	skb_set_transport_header(packet.skb, sizeof(struct iphdr));
	__skb_pull(packet.skb, sizeof(struct iphdr));
#ifdef CONFIG_RUST_TCP_CONNECTION_CORE
	rust_tcp_test_reset();
#endif
	ret = tcp_v4_do_rcv(listener->sk, packet.skb);
	KUNIT_EXPECT_EQ(test, 0, ret);
#ifdef CONFIG_RUST_TCP_CONNECTION_CORE
	unsigned int events;

	events = rust_tcp_test_event_count(RUST_TCP_EVENT_RECEIVE_STATE);
	KUNIT_EXPECT_EQ(test, 1, events);
	rust_tcp_test_reset();
#endif
}
#endif

static void tcp_core_ip_dispatch(struct kunit *test)
{
	struct tcp_core_skb packet;
	struct socket *listener;

	listener = tcp_core_listener(test);
	packet = tcp_core_rx_skb(htonl(0x7f000002), htonl(INADDR_LOOPBACK),
				 htons(40000),
				 inet_sk(listener->sk)->inet_sport, true, false,
				 false);
	KUNIT_ASSERT_NOT_NULL(test, packet.skb);

	skb_reset_network_header(packet.skb);
	skb_set_transport_header(packet.skb, sizeof(struct iphdr));
	__skb_pull(packet.skb, sizeof(struct iphdr));
#ifdef CONFIG_RUST_TCP_CONNECTION_CORE
	rust_tcp_test_reset();
#endif
	rcu_read_lock();
	ip_protocol_deliver_rcu(&init_net, packet.skb, IPPROTO_TCP);
	rcu_read_unlock();
#ifdef CONFIG_RUST_TCP_CONNECTION_CORE
	unsigned int events;

	events = rust_tcp_test_event_count(RUST_TCP_EVENT_RECEIVE_STATE);
	KUNIT_EXPECT_EQ(test, 1, events);
	rust_tcp_test_reset();
#endif
}

static void tcp_core_request_window(struct kunit *test)
{
	struct flowi4 fl4 = {
		.daddr = htonl(0x7f000002),
		.saddr = htonl(INADDR_LOOPBACK),
		.flowi4_proto = IPPROTO_TCP,
	};
	struct request_sock *req;
	struct socket *listener;
	struct rtable *rt;
	unsigned int rcv_wscale;

	listener = tcp_core_listener(test);
	rt = ip_route_output_key(&init_net, &fl4);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rt));
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, tcp_core_release_route, rt));

	req = inet_reqsk_alloc(&tcp_request_sock_ops, listener->sk, true);
	KUNIT_ASSERT_NOT_NULL(test, req);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, tcp_core_release_request, req));
	inet_rsk(req)->wscale_ok = 1;
	inet_rsk(req)->tstamp_ok = 1;

	tcp_openreq_init_rwin(req, listener->sk, &rt->dst);
	KUNIT_EXPECT_GT(test, req->rsk_rcv_wnd, 0);
	KUNIT_EXPECT_GT(test, req->rsk_window_clamp, 0);
	rcv_wscale = inet_rsk(req)->rcv_wscale;
	KUNIT_EXPECT_LE(test, rcv_wscale, TCP_MAX_WSCALE);
}

#ifdef CONFIG_RUST_TCP_CONNECTION_CORE
static void tcp_core_request_window_failure(struct kunit *test)
{
	struct flowi4 fl4 = {
		.daddr = htonl(0x7f000002),
		.saddr = htonl(INADDR_LOOPBACK),
		.flowi4_proto = IPPROTO_TCP,
	};
	struct request_sock *req;
	struct socket *listener;
	struct rtable *rt;

	listener = tcp_core_listener(test);
	rt = ip_route_output_key(&init_net, &fl4);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rt));
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, tcp_core_release_route, rt));
	req = inet_reqsk_alloc(&tcp_request_sock_ops, listener->sk, true);
	KUNIT_ASSERT_NOT_NULL(test, req);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, tcp_core_release_request, req));
	req->rsk_rcv_wnd = 0x1234;

	rust_tcp_test_reset();
	rust_tcp_test_fail_next(RUST_TCP_FAIL_REQUEST_WINDOW);
	tcp_openreq_init_rwin(req, listener->sk, &rt->dst);
	KUNIT_EXPECT_EQ(test, 0x1234, req->rsk_rcv_wnd);
	KUNIT_EXPECT_EQ(test, 1, rust_tcp_test_failure_count());
	rust_tcp_test_reset();
}

static void tcp_core_request_failure(struct kunit *test)
{
	struct tcp_core_skb packet;
	struct socket *listener;
	int ret;

	listener = tcp_core_listener(test);
	packet = tcp_core_rx_skb(htonl(0x7f000002), htonl(INADDR_LOOPBACK),
				 htons(40000),
				 inet_sk(listener->sk)->inet_sport, true, false,
				 false);
	KUNIT_ASSERT_NOT_NULL(test, packet.skb);

	rust_tcp_test_reset();
	rust_tcp_test_fail_next(RUST_TCP_FAIL_REQUEST);
	ret = tcp_v4_conn_request(listener->sk, packet.skb);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, rust_tcp_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_tcp_test_event_count(RUST_TCP_EVENT_REQUEST_DROP));
	rust_tcp_test_reset();
	kfree_skb(packet.skb);
}
#endif

static void tcp_core_receive_checksum(struct kunit *test)
{
	struct tcp_core_skb packet;
	struct socket *socket;
	int ret;

	socket = tcp_core_socket(test);
	packet = tcp_core_rx_skb(htonl(0x7f000002), htonl(INADDR_LOOPBACK),
				 htons(40000), htons(65000), false, true, true);
	KUNIT_ASSERT_NOT_NULL(test, packet.skb);
#ifdef CONFIG_RUST_TCP_CONNECTION_CORE
	rust_tcp_test_reset();
#endif
	ret = tcp_v4_do_rcv(socket->sk, packet.skb);
	KUNIT_EXPECT_EQ(test, 0, ret);
#ifdef CONFIG_RUST_TCP_CONNECTION_CORE
	unsigned int events;

	events = rust_tcp_test_event_count(RUST_TCP_EVENT_RECEIVE_CHECKSUM);
	KUNIT_EXPECT_EQ(test, 1, events);
	rust_tcp_test_reset();
#endif
}

#ifdef CONFIG_RUST_TCP_CONNECTION_CORE
static void tcp_core_receive_failure(struct kunit *test)
{
	struct tcp_core_skb packet;
	struct socket *socket;
	int ret;

	socket = tcp_core_socket(test);
	packet = tcp_core_rx_skb(htonl(0x7f000002), htonl(INADDR_LOOPBACK),
				 htons(40000), htons(65000), false, true,
				 false);
	KUNIT_ASSERT_NOT_NULL(test, packet.skb);

	rust_tcp_test_reset();
	rust_tcp_test_fail_next(RUST_TCP_FAIL_RECEIVE);
	ret = tcp_v4_do_rcv(socket->sk, packet.skb);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, rust_tcp_test_failure_count());
	rust_tcp_test_reset();
}
#endif

static void tcp_core_worker(struct work_struct *work)
{
	struct tcp_core_worker *worker =
		container_of(work, struct tcp_core_worker, work);
	struct socket *socket;

	worker->error = sock_create_kern(&init_net, AF_INET, SOCK_STREAM,
					 IPPROTO_TCP, &socket);
	if (!worker->error)
		sock_release(socket);
	complete(&worker->done);
}

static unsigned long tcp_core_wait(struct tcp_core_worker *worker)
{
	unsigned long timeout = msecs_to_jiffies(TCP_CORE_TIMEOUT_MS);

	return wait_for_completion_timeout(&worker->done, timeout);
}

static void tcp_core_concurrent_lifecycle(struct kunit *test)
{
	struct tcp_core_worker *workers;
	unsigned int i;

	workers = kunit_kcalloc(test, TCP_CORE_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	for (i = 0; i < TCP_CORE_WORKERS; i++) {
		init_completion(&workers[i].done);
		INIT_WORK(&workers[i].work, tcp_core_worker);
		queue_work(system_dfl_wq, &workers[i].work);
	}
	for (i = 0; i < TCP_CORE_WORKERS; i++) {
		unsigned long remaining;

		remaining = tcp_core_wait(&workers[i]);
		KUNIT_ASSERT_TRUE(test, remaining);
		KUNIT_EXPECT_EQ(test, 0, workers[i].error);
	}
}

static struct kunit_case tcp_connection_core_test_cases[] = {
	KUNIT_CASE(tcp_core_lifecycle),
	KUNIT_CASE(tcp_core_connect_validation),
	KUNIT_CASE(tcp_core_connect_success),
#ifdef CONFIG_RUST_TCP_CONNECTION_CORE
	KUNIT_CASE(tcp_core_connect_failure),
	KUNIT_CASE(tcp_core_connect_stage_failures),
#endif
	KUNIT_CASE(tcp_core_request_drop),
#if defined(CONFIG_RUST_TCP_CONNECTION_CORE) && !IS_ENABLED(CONFIG_KASAN)
	KUNIT_CASE(tcp_core_listen_dispatch),
#endif
	KUNIT_CASE(tcp_core_ip_dispatch),
	KUNIT_CASE(tcp_core_request_window),
#ifdef CONFIG_RUST_TCP_CONNECTION_CORE
	KUNIT_CASE(tcp_core_request_window_failure),
	KUNIT_CASE(tcp_core_request_failure),
#endif
	KUNIT_CASE(tcp_core_receive_checksum),
#ifdef CONFIG_RUST_TCP_CONNECTION_CORE
	KUNIT_CASE(tcp_core_receive_failure),
#endif
	KUNIT_CASE(tcp_core_concurrent_lifecycle),
	{}
};

static int tcp_core_suite_init(struct kunit *test)
{
	int ret;

	rtnl_lock();
	ret = dev_open(init_net.loopback_dev, NULL);
	rtnl_unlock();
	return ret;
}

static struct kunit_suite tcp_connection_core_test_suite = {
	.name = "tcp_connection_core",
	.init = tcp_core_suite_init,
	.test_cases = tcp_connection_core_test_cases,
};

kunit_test_suite(tcp_connection_core_test_suite);
