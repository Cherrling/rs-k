// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/in.h>
#include <linux/netdevice.h>
#include <linux/rtnetlink.h>
#include <linux/tcp-v4-receive-rust.h>
#include <linux/workqueue.h>
#include <net/ip.h>
#include <net/route.h>
#include <net/sock.h>
#include <net/tcp.h>

#define TCP_V4_RECEIVE_WORKERS 4
#define TCP_V4_RECEIVE_TIMEOUT_MS 2000

#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
#define TCP_V4_RECEIVE_EXPECT_EVENT(test, expected, event) \
	KUNIT_EXPECT_EQ(test, expected, rust_tcp_v4_test_event_count(event))
#endif

struct tcp_v4_receive_packet {
	struct sk_buff *skb;
	struct rtable *rt;
};

struct tcp_v4_receive_worker {
	struct work_struct work;
	struct completion done;
	atomic_t errors;
	unsigned int index;
};

static void tcp_v4_receive_release_socket(void *data)
{
	struct socket *socket = data;

	sock_release(socket);
}

static struct socket *tcp_v4_receive_socket(struct kunit *test)
{
	struct socket *socket;
	int ret;

	ret = sock_create_kern(&init_net, AF_INET, SOCK_STREAM, IPPROTO_TCP,
			       &socket);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, tcp_v4_receive_release_socket,
					 socket));
	return socket;
}

static struct socket *tcp_v4_receive_listener(struct kunit *test)
{
	struct sockaddr_in address = {
		.sin_family = AF_INET,
		.sin_addr.s_addr = htonl(INADDR_ANY),
	};
	struct socket *socket;

	socket = tcp_v4_receive_socket(test);
	KUNIT_ASSERT_EQ(test, 0,
			kernel_bind(socket, (struct sockaddr_unsized *)&address,
				    sizeof(address)));
	KUNIT_ASSERT_EQ(test, 0, kernel_listen(socket, 8));
	return socket;
}

static struct tcp_v4_receive_packet
tcp_v4_receive_build(__be32 saddr, __be32 daddr, __be16 sport, __be16 dport,
		     bool syn, bool ack, bool bad_checksum, u8 doff)
{
	struct tcp_v4_receive_packet packet = {};
	struct flowi4 fl4 = {
		.daddr = daddr,
		.saddr = saddr,
		.flowi4_proto = IPPROTO_TCP,
		.fl4_sport = sport,
		.fl4_dport = dport,
	};
	struct tcphdr *th;
	struct iphdr *iph;
	unsigned int tcp_len;

	tcp_len = doff * 4;
	packet.skb = alloc_skb(MAX_HEADER + sizeof(*iph) + tcp_len, GFP_KERNEL);
	if (!packet.skb)
		return packet;

	skb_reserve(packet.skb, MAX_HEADER);
	iph = skb_put(packet.skb, sizeof(*iph));
	th = skb_put(packet.skb, tcp_len);
	memset(iph, 0, sizeof(*iph));
	memset(th, 0, tcp_len);

	iph->version = 4;
	iph->ihl = sizeof(*iph) / 4;
	iph->tot_len = htons(sizeof(*iph) + tcp_len);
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
	th->doff = doff;
	th->syn = syn;
	th->ack = ack;
	th->check = tcp_v4_check(tcp_len, saddr, daddr,
				 csum_partial(th, tcp_len, 0));

	skb_reset_network_header(packet.skb);
	skb_set_transport_header(packet.skb, sizeof(*iph));
	TCP_SKB_CB(packet.skb)->seq = ntohl(th->seq);
	TCP_SKB_CB(packet.skb)->end_seq = TCP_SKB_CB(packet.skb)->seq +
					  th->syn + th->fin + tcp_len -
					  th->doff * 4;
	TCP_SKB_CB(packet.skb)->ack_seq = ntohl(th->ack_seq);
	TCP_SKB_CB(packet.skb)->tcp_flags = tcp_flags_ntohs(th);
	TCP_SKB_CB(packet.skb)->ip_dsfield = ipv4_get_dsfield(iph);
	TCP_SKB_CB(packet.skb)->sacked = 0;

	packet.skb->protocol = htons(ETH_P_IP);
	packet.skb->dev = init_net.loopback_dev;
	packet.skb->skb_iif = LOOPBACK_IFINDEX;
	packet.skb->pkt_type = PACKET_HOST;
	packet.skb->ip_summed = CHECKSUM_NONE;

	packet.rt = ip_route_output_key(&init_net, &fl4);
	if (IS_ERR(packet.rt)) {
		kfree_skb(packet.skb);
		packet.skb = NULL;
		packet.rt = NULL;
		return packet;
	}
	skb_dst_set(packet.skb, &packet.rt->dst);

	if (bad_checksum)
		th->check ^= 0xffff;
	__skb_pull(packet.skb, sizeof(*iph));
	return packet;
}

static void tcp_v4_receive_deliver(struct sk_buff *skb)
{
	rcu_read_lock();
	ip_protocol_deliver_rcu(&init_net, skb, IPPROTO_TCP);
	rcu_read_unlock();
}

static __be16 tcp_v4_receive_source_port(void)
{
	return htons(get_random_u16() | 1024);
}

static void tcp_v4_receive_otherhost(struct kunit *test)
{
	struct tcp_v4_receive_packet packet;

	packet = tcp_v4_receive_build(htonl(0x7f000002), htonl(INADDR_LOOPBACK),
				      htons(40000), htons(40001), false, true,
				      false, sizeof(struct tcphdr) / 4);
	KUNIT_ASSERT_NOT_NULL(test, packet.skb);
	packet.skb->pkt_type = PACKET_OTHERHOST;
#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
	rust_tcp_v4_test_reset();
#endif
	tcp_v4_receive_deliver(packet.skb);
#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 0, RUST_TCP_V4_EVENT_PACKET_HOST);
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 0, RUST_TCP_V4_EVENT_LOOKUP);
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 1, RUST_TCP_V4_EVENT_DROP);
	rust_tcp_v4_test_reset();
#endif
}

static void tcp_v4_receive_malformed_header(struct kunit *test)
{
	struct tcp_v4_receive_packet packet;

	packet = tcp_v4_receive_build(htonl(0x7f000002), htonl(INADDR_LOOPBACK),
				      htons(40000), htons(40001), false, true,
				      false, 4);
	KUNIT_ASSERT_NOT_NULL(test, packet.skb);
#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
	rust_tcp_v4_test_reset();
#endif
	tcp_v4_receive_deliver(packet.skb);
#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 1, RUST_TCP_V4_EVENT_PACKET_HOST);
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 0, RUST_TCP_V4_EVENT_CHECKSUM);
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 1, RUST_TCP_V4_EVENT_DROP);
	rust_tcp_v4_test_reset();
#endif
}

static void tcp_v4_receive_checksum_failure(struct kunit *test)
{
	struct tcp_v4_receive_packet packet;

	packet = tcp_v4_receive_build(htonl(0x7f000002), htonl(INADDR_LOOPBACK),
				      htons(41000), htons(41001), false, true,
				      true, sizeof(struct tcphdr) / 4);
	KUNIT_ASSERT_NOT_NULL(test, packet.skb);
#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
	rust_tcp_v4_test_reset();
#endif
	tcp_v4_receive_deliver(packet.skb);
#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 1, RUST_TCP_V4_EVENT_CHECKSUM);
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 1, RUST_TCP_V4_EVENT_DROP);
	rust_tcp_v4_test_reset();
#endif
}

static void tcp_v4_receive_no_socket_reset(struct kunit *test)
{
	struct tcp_v4_receive_packet packet;

	packet = tcp_v4_receive_build(htonl(0x7f000002), htonl(INADDR_LOOPBACK),
				      htons(42000), htons(42001), false, true,
				      false, sizeof(struct tcphdr) / 4);
	KUNIT_ASSERT_NOT_NULL(test, packet.skb);
#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
	rust_tcp_v4_test_reset();
#endif
	tcp_v4_receive_deliver(packet.skb);
#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 1, RUST_TCP_V4_EVENT_NO_SOCKET);
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 0, RUST_TCP_V4_EVENT_CHECKSUM);
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 1, RUST_TCP_V4_EVENT_DROP);
	rust_tcp_v4_test_reset();
#endif
}

static void tcp_v4_receive_listener_dispatch(struct kunit *test)
{
	struct tcp_v4_receive_packet packet;
	struct socket *listener;
	__be16 sport;

	listener = tcp_v4_receive_listener(test);
	sport = tcp_v4_receive_source_port();
	packet = tcp_v4_receive_build(htonl(0x7f000002), htonl(INADDR_LOOPBACK),
				      sport, inet_sk(listener->sk)->inet_sport,
				      true, false, false,
				      sizeof(struct tcphdr) / 4);
	KUNIT_ASSERT_NOT_NULL(test, packet.skb);
#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
	rust_tcp_v4_test_reset();
#endif
	tcp_v4_receive_deliver(packet.skb);
#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 1, RUST_TCP_V4_EVENT_PACKET_HOST);
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 1, RUST_TCP_V4_EVENT_LOOKUP);
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 0, RUST_TCP_V4_EVENT_NO_SOCKET);
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 1, RUST_TCP_V4_EVENT_POLICY);
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 1, RUST_TCP_V4_EVENT_HASH);
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 0, RUST_TCP_V4_EVENT_FILTER);
	KUNIT_EXPECT_EQ(test, 0, rust_tcp_v4_test_last_reason());
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 1, RUST_TCP_V4_EVENT_FILL);
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 0, RUST_TCP_V4_EVENT_DROP);
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 1, RUST_TCP_V4_EVENT_LISTENER);
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 1, RUST_TCP_V4_EVENT_PROCESS);
	rust_tcp_v4_test_reset();
#endif
#ifdef CONFIG_RUST_TCP_CONNECTION_CORE
	KUNIT_EXPECT_GE(test, inet_csk_reqsk_queue_len(listener->sk), 1);
#else
	KUNIT_EXPECT_EQ(test, TCP_LISTEN, listener->sk->sk_state);
#endif
}

static void tcp_v4_receive_request_retransmit(struct kunit *test)
{
	struct tcp_v4_receive_packet packet;
	struct socket *listener;
	__be16 sport;

	listener = tcp_v4_receive_listener(test);
	sport = tcp_v4_receive_source_port();
	packet = tcp_v4_receive_build(htonl(0x7f000002), htonl(INADDR_LOOPBACK),
				      sport, inet_sk(listener->sk)->inet_sport,
				      true, false, false,
				      sizeof(struct tcphdr) / 4);
	KUNIT_ASSERT_NOT_NULL(test, packet.skb);
	tcp_v4_receive_deliver(packet.skb);

	packet = tcp_v4_receive_build(htonl(0x7f000002), htonl(INADDR_LOOPBACK),
				      sport, inet_sk(listener->sk)->inet_sport,
				      true, false, false,
				      sizeof(struct tcphdr) / 4);
	KUNIT_ASSERT_NOT_NULL(test, packet.skb);
#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
	rust_tcp_v4_test_reset();
#endif
	tcp_v4_receive_deliver(packet.skb);
#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 1, RUST_TCP_V4_EVENT_REQUEST);
	rust_tcp_v4_test_reset();
#endif
}

#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
static void tcp_v4_receive_process_failure(struct kunit *test)
{
	struct tcp_v4_receive_packet packet;
	struct socket *listener;
	__be16 sport;

	listener = tcp_v4_receive_listener(test);
	sport = tcp_v4_receive_source_port();
	packet = tcp_v4_receive_build(htonl(0x7f000002), htonl(INADDR_LOOPBACK),
				      sport, inet_sk(listener->sk)->inet_sport,
				      true, false, false,
				      sizeof(struct tcphdr) / 4);
	KUNIT_ASSERT_NOT_NULL(test, packet.skb);

	rust_tcp_v4_test_reset();
	rust_tcp_v4_test_fail_next(RUST_TCP_V4_FAIL_PROCESS);
	tcp_v4_receive_deliver(packet.skb);
	KUNIT_EXPECT_EQ(test, 1, rust_tcp_v4_test_failure_count());
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 0, RUST_TCP_V4_EVENT_LISTENER);
	TCP_V4_RECEIVE_EXPECT_EVENT(test, 1, RUST_TCP_V4_EVENT_DROP);
	rust_tcp_v4_test_reset();
}
#endif

static void tcp_v4_receive_worker(struct work_struct *work)
{
	struct tcp_v4_receive_worker *worker =
		container_of(work, struct tcp_v4_receive_worker, work);
	struct tcp_v4_receive_packet packet;
	__be16 sport;

	sport = htons(47000 + worker->index);
	packet = tcp_v4_receive_build(htonl(0x7f000002), htonl(INADDR_LOOPBACK),
				      sport, htons(48000), false, true,
				      worker->index & 1,
				      sizeof(struct tcphdr) / 4);
	if (!packet.skb) {
		atomic_inc(&worker->errors);
		goto out;
	}
	tcp_v4_receive_deliver(packet.skb);

out:
	complete(&worker->done);
}

static void tcp_v4_receive_concurrent(struct kunit *test)
{
	struct tcp_v4_receive_worker *workers;
	unsigned long timeout = msecs_to_jiffies(TCP_V4_RECEIVE_TIMEOUT_MS);
	unsigned int index;

	workers = kunit_kcalloc(test, TCP_V4_RECEIVE_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	for (index = 0; index < TCP_V4_RECEIVE_WORKERS; index++) {
		workers[index].index = index;
		atomic_set(&workers[index].errors, 0);
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, tcp_v4_receive_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}
	for (index = 0; index < TCP_V4_RECEIVE_WORKERS; index++) {
		unsigned long remaining;

		remaining = wait_for_completion_timeout(&workers[index].done,
							timeout);
		KUNIT_ASSERT_TRUE(test, remaining);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
}

static struct kunit_case tcp_v4_receive_test_cases[] = {
	KUNIT_CASE(tcp_v4_receive_otherhost),
	KUNIT_CASE(tcp_v4_receive_malformed_header),
	KUNIT_CASE(tcp_v4_receive_checksum_failure),
	KUNIT_CASE(tcp_v4_receive_no_socket_reset),
	KUNIT_CASE(tcp_v4_receive_listener_dispatch),
	KUNIT_CASE(tcp_v4_receive_request_retransmit),
#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
	KUNIT_CASE(tcp_v4_receive_process_failure),
#endif
	KUNIT_CASE(tcp_v4_receive_concurrent),
	{}
};

static int tcp_v4_receive_suite_init(struct kunit *test)
{
	int ret;

	rtnl_lock();
	ret = dev_open(init_net.loopback_dev, NULL);
	rtnl_unlock();
	return ret;
}

static struct kunit_suite tcp_v4_receive_test_suite = {
	.name = "tcp_v4_receive_entry",
	.init = tcp_v4_receive_suite_init,
	.test_cases = tcp_v4_receive_test_cases,
};

kunit_test_suite(tcp_v4_receive_test_suite);

MODULE_DESCRIPTION("KUnit tests for the IPv4 TCP receive entry");
MODULE_LICENSE("GPL");
