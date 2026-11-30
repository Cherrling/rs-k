// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/in.h>
#include <linux/netdevice.h>
#include <linux/rtnetlink.h>
#include <linux/tcp-established-input-rust.h>
#include <linux/workqueue.h>
#include <net/ip.h>
#include <net/route.h>
#include <net/sock.h>
#include <net/tcp.h>

#define TCP_ESTABLISHED_WORKERS 4
#define TCP_ESTABLISHED_TIMEOUT_MS 2000
#define TCP_ESTABLISHED_SEQ 0x12345678U
#define TCP_ESTABLISHED_ACK 0x87654321U

#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
#define TCP_ESTABLISHED_EXPECT_EVENT(test, expected, event) \
	KUNIT_EXPECT_EQ(test, expected,                     \
			rust_tcp_established_test_event_count(event))
#endif

struct tcp_established_worker {
	struct work_struct work;
	struct completion done;
	struct socket *socket;
	atomic_t errors;
};

static void tcp_established_release_socket(void *data)
{
	struct socket *socket = data;

	socket->sk->sk_state = TCP_CLOSE;
	sock_release(socket);
}

static struct socket *tcp_established_socket(struct kunit *test)
{
	struct tcp_sock *tp;
	struct socket *socket;
	int ret;

	ret = sock_create_kern(&init_net, AF_INET, SOCK_STREAM, IPPROTO_TCP,
			       &socket);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, tcp_established_release_socket,
					 socket));

	socket->sk->sk_state = TCP_ESTABLISHED;
	socket->sk->sk_forward_alloc = 1 << 20;
	socket->sk->sk_rcvbuf = 1 << 20;
	socket->sk->sk_rcvlowat = 1;
	tp = tcp_sk(socket->sk);
	inet_csk(socket->sk)->icsk_ack.rcv_mss = 536;
	tp->rcv_nxt = TCP_ESTABLISHED_SEQ;
	tp->rcv_wup = TCP_ESTABLISHED_SEQ;
	tp->copied_seq = TCP_ESTABLISHED_SEQ;
	tp->rcv_wnd = 65535;
	tp->rcv_ssthresh = 65535;
	tp->window_clamp = 65535;
	tp->snd_wnd = 65535;
	tp->max_window = 65535;
	tp->snd_una = TCP_ESTABLISHED_ACK;
	tp->snd_nxt = TCP_ESTABLISHED_ACK;
	tp->write_seq = TCP_ESTABLISHED_ACK;
	tp->tcp_header_len = sizeof(struct tcphdr);
	tp->pred_flags = 0;
	tp->rx_opt.tstamp_ok = 0;
	return socket;
}

static struct sk_buff *tcp_established_build(bool ack, bool rst, bool syn,
					     bool bad_checksum,
					     unsigned int payload_len, u8 doff)
{
	struct flowi4 fl4 = {
		.daddr = htonl(INADDR_LOOPBACK),
		.saddr = htonl(0x7f000002),
		.flowi4_proto = IPPROTO_TCP,
		.fl4_sport = htons(39000),
		.fl4_dport = htons(39001),
	};
	struct sk_buff *skb;
	struct rtable *rt;
	struct tcphdr *th;
	struct iphdr *iph;
	unsigned int tcp_len;

	tcp_len = (doff << 2) + payload_len;
	skb = alloc_skb(MAX_HEADER + sizeof(*iph) + tcp_len, GFP_KERNEL);
	if (!skb)
		return NULL;

	skb_reserve(skb, MAX_HEADER);
	iph = skb_put(skb, sizeof(*iph));
	th = skb_put(skb, tcp_len);
	memset(iph, 0, sizeof(*iph));
	memset(th, 0, tcp_len);

	iph->version = 4;
	iph->ihl = sizeof(*iph) / 4;
	iph->tot_len = htons(sizeof(*iph) + tcp_len);
	iph->id = get_random_u16();
	iph->ttl = 64;
	iph->protocol = IPPROTO_TCP;
	iph->saddr = fl4.saddr;
	iph->daddr = fl4.daddr;
	iph->check = ip_fast_csum(iph, iph->ihl);

	th->source = fl4.fl4_sport;
	th->dest = fl4.fl4_dport;
	th->seq = htonl(TCP_ESTABLISHED_SEQ);
	th->ack_seq = htonl(ack ? TCP_ESTABLISHED_ACK : 0);
	th->doff = doff;
	th->ack = ack;
	th->rst = rst;
	th->syn = syn;
	th->check = tcp_v4_check(tcp_len, iph->saddr, iph->daddr,
				 csum_partial(th, tcp_len, 0));

	skb_reset_network_header(skb);
	skb_set_transport_header(skb, sizeof(*iph));
	TCP_SKB_CB(skb)->seq = TCP_ESTABLISHED_SEQ;
	TCP_SKB_CB(skb)->end_seq = TCP_ESTABLISHED_SEQ + payload_len;
	TCP_SKB_CB(skb)->ack_seq = ntohl(th->ack_seq);
	TCP_SKB_CB(skb)->tcp_flags = tcp_flags_ntohs(th);
	TCP_SKB_CB(skb)->ip_dsfield = ipv4_get_dsfield(iph);
	TCP_SKB_CB(skb)->sacked = 0;

	skb->protocol = htons(ETH_P_IP);
	skb->dev = init_net.loopback_dev;
	skb->skb_iif = LOOPBACK_IFINDEX;
	skb->pkt_type = PACKET_HOST;

	rt = ip_route_output_key(&init_net, &fl4);
	if (IS_ERR(rt)) {
		kfree_skb(skb);
		return NULL;
	}
	skb_dst_set(skb, &rt->dst);
	if (bad_checksum) {
		th->check ^= 0xffff;
		skb->ip_summed = CHECKSUM_NONE;
	} else {
		skb->ip_summed = CHECKSUM_UNNECESSARY;
	}
	__skb_pull(skb, sizeof(*iph));
	return skb;
}

static void tcp_established_arm_fast(struct socket *socket, struct sk_buff *skb)
{
	struct tcp_sock *tp = tcp_sk(socket->sk);

	tp->tcp_header_len = tcp_hdr(skb)->doff << 2;
	tp->pred_flags = tcp_flag_word(tcp_hdr(skb)) &
			 ~(TCP_RESERVED_BITS | TCP_FLAG_PSH);
}

static void tcp_established_deliver(struct sock *sk, struct sk_buff *skb)
{
	local_bh_disable();
	bh_lock_sock_nested(sk);
	tcp_rcv_established(sk, skb);
	bh_unlock_sock(sk);
	local_bh_enable();
}

static void tcp_established_fast_ack(struct kunit *test)
{
	struct socket *socket;
	struct sk_buff *skb;
	struct tcp_sock *tp;

	socket = tcp_established_socket(test);
	skb = tcp_established_build(true, false, false, false, 0,
				    sizeof(struct tcphdr) / 4);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	tcp_established_arm_fast(socket, skb);
	tp = tcp_sk(socket->sk);
#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
	rust_tcp_established_test_reset();
#endif
	tcp_established_deliver(socket->sk, skb);
#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
	TCP_ESTABLISHED_EXPECT_EVENT(test, 1,
				     RUST_TCP_ESTABLISHED_EVENT_PREDICTED);
	TCP_ESTABLISHED_EXPECT_EVENT(test, 1,
				     RUST_TCP_ESTABLISHED_EVENT_FAST_ACK);
	TCP_ESTABLISHED_EXPECT_EVENT(test, 0, RUST_TCP_ESTABLISHED_EVENT_DROP);
	rust_tcp_established_test_reset();
#endif
	KUNIT_EXPECT_EQ(test, TCP_ESTABLISHED_SEQ, tp->rcv_nxt);
}

static void tcp_established_fast_data(struct kunit *test)
{
	struct socket *socket;
	struct sk_buff *skb;
	struct tcp_sock *tp;
	const unsigned int payload_len = 32;

	socket = tcp_established_socket(test);
	skb = tcp_established_build(true, false, false, false, payload_len,
				    sizeof(struct tcphdr) / 4);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	tcp_established_arm_fast(socket, skb);
	tp = tcp_sk(socket->sk);
#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
	rust_tcp_established_test_reset();
#endif
	tcp_established_deliver(socket->sk, skb);
#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
	TCP_ESTABLISHED_EXPECT_EVENT(test, 1,
				     RUST_TCP_ESTABLISHED_EVENT_PREDICTED);
	TCP_ESTABLISHED_EXPECT_EVENT(test, 1,
				     RUST_TCP_ESTABLISHED_EVENT_FAST_DATA);
	TCP_ESTABLISHED_EXPECT_EVENT(test, 0,
				     RUST_TCP_ESTABLISHED_EVENT_CHECKSUM);
	TCP_ESTABLISHED_EXPECT_EVENT(test, 0,
				     RUST_TCP_ESTABLISHED_EVENT_WINDOW);
	TCP_ESTABLISHED_EXPECT_EVENT(test, 0,
				     RUST_TCP_ESTABLISHED_EVENT_MEMORY);
	TCP_ESTABLISHED_EXPECT_EVENT(test, 0, RUST_TCP_ESTABLISHED_EVENT_DROP);
	rust_tcp_established_test_reset();
#endif
	KUNIT_EXPECT_EQ(test, TCP_ESTABLISHED_SEQ + payload_len, tp->rcv_nxt);
}

static void tcp_established_checksum_failure(struct kunit *test)
{
	struct socket *socket;
	struct sk_buff *skb;

	socket = tcp_established_socket(test);
	skb = tcp_established_build(true, false, false, true, 0,
				    sizeof(struct tcphdr) / 4);
	KUNIT_ASSERT_NOT_NULL(test, skb);
#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
	rust_tcp_established_test_reset();
#endif
	tcp_established_deliver(socket->sk, skb);
#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
	TCP_ESTABLISHED_EXPECT_EVENT(test, 1, RUST_TCP_ESTABLISHED_EVENT_SLOW);
	TCP_ESTABLISHED_EXPECT_EVENT(test, 1,
				     RUST_TCP_ESTABLISHED_EVENT_CHECKSUM);
	TCP_ESTABLISHED_EXPECT_EVENT(test, 1, RUST_TCP_ESTABLISHED_EVENT_DROP);
	KUNIT_EXPECT_EQ(test, SKB_DROP_REASON_TCP_CSUM,
			rust_tcp_established_test_last_reason());
	rust_tcp_established_test_reset();
#endif
}

static void tcp_established_invalid_flags(struct kunit *test)
{
	struct socket *socket;
	struct sk_buff *skb;

	socket = tcp_established_socket(test);
	skb = tcp_established_build(false, false, false, false, 0,
				    sizeof(struct tcphdr) / 4);
	KUNIT_ASSERT_NOT_NULL(test, skb);
#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
	rust_tcp_established_test_reset();
#endif
	tcp_established_deliver(socket->sk, skb);
#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
	TCP_ESTABLISHED_EXPECT_EVENT(test, 1, RUST_TCP_ESTABLISHED_EVENT_DROP);
	KUNIT_EXPECT_EQ(test, SKB_DROP_REASON_TCP_FLAGS,
			rust_tcp_established_test_last_reason());
	rust_tcp_established_test_reset();
#endif
}

static void tcp_established_header_too_small(struct kunit *test)
{
	struct socket *socket;
	struct sk_buff *skb;

	socket = tcp_established_socket(test);
	skb = tcp_established_build(true, false, false, false, 0, 4);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	tcp_established_arm_fast(socket, skb);
	tcp_sk(socket->sk)->tcp_header_len = sizeof(struct tcphdr);
#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
	rust_tcp_established_test_reset();
#endif
	tcp_established_deliver(socket->sk, skb);
#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
	TCP_ESTABLISHED_EXPECT_EVENT(test, 1, RUST_TCP_ESTABLISHED_EVENT_DROP);
	KUNIT_EXPECT_EQ(test, SKB_DROP_REASON_PKT_TOO_SMALL,
			rust_tcp_established_test_last_reason());
	rust_tcp_established_test_reset();
#endif
}

static void tcp_established_slow_ack(struct kunit *test)
{
	struct socket *socket;
	struct sk_buff *skb;

	socket = tcp_established_socket(test);
	skb = tcp_established_build(true, false, false, false, 0,
				    sizeof(struct tcphdr) / 4);
	KUNIT_ASSERT_NOT_NULL(test, skb);
#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
	rust_tcp_established_test_reset();
#endif
	tcp_established_deliver(socket->sk, skb);
#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
	TCP_ESTABLISHED_EXPECT_EVENT(test, 1, RUST_TCP_ESTABLISHED_EVENT_SLOW);
	TCP_ESTABLISHED_EXPECT_EVENT(test, 1,
				     RUST_TCP_ESTABLISHED_EVENT_VALIDATE);
	TCP_ESTABLISHED_EXPECT_EVENT(test, 1, RUST_TCP_ESTABLISHED_EVENT_ACK);
	TCP_ESTABLISHED_EXPECT_EVENT(test, 1, RUST_TCP_ESTABLISHED_EVENT_DATA);
	TCP_ESTABLISHED_EXPECT_EVENT(test, 0, RUST_TCP_ESTABLISHED_EVENT_DROP);
	rust_tcp_established_test_reset();
#endif
}

#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
static void tcp_established_failure_injection(struct kunit *test)
{
	struct socket *socket;
	struct sk_buff *skb;

	socket = tcp_established_socket(test);
	skb = tcp_established_build(true, false, false, false, 0,
				    sizeof(struct tcphdr) / 4);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	tcp_established_arm_fast(socket, skb);

	rust_tcp_established_test_reset();
	rust_tcp_established_test_fail_next(RUST_TCP_ESTABLISHED_FAIL_FAST);
	tcp_established_deliver(socket->sk, skb);
	KUNIT_EXPECT_EQ(test, 1, rust_tcp_established_test_failure_count());
	TCP_ESTABLISHED_EXPECT_EVENT(test, 1,
				     RUST_TCP_ESTABLISHED_EVENT_PREDICTED);
	TCP_ESTABLISHED_EXPECT_EVENT(test, 0,
				     RUST_TCP_ESTABLISHED_EVENT_FAST_ACK);
	TCP_ESTABLISHED_EXPECT_EVENT(test, 1, RUST_TCP_ESTABLISHED_EVENT_DROP);
	rust_tcp_established_test_reset();
}
#endif

static void tcp_established_worker(struct work_struct *work)
{
	struct tcp_established_worker *worker =
		container_of(work, struct tcp_established_worker, work);
	struct sk_buff *skb;

	skb = tcp_established_build(true, false, false, false, 0,
				    sizeof(struct tcphdr) / 4);
	if (!skb) {
		atomic_inc(&worker->errors);
		goto out;
	}
	tcp_established_arm_fast(worker->socket, skb);
	tcp_established_deliver(worker->socket->sk, skb);

out:
	complete(&worker->done);
}

static void tcp_established_concurrent(struct kunit *test)
{
	struct tcp_established_worker *workers;
	unsigned long timeout = msecs_to_jiffies(TCP_ESTABLISHED_TIMEOUT_MS);
	unsigned int index;

	workers = kunit_kcalloc(test, TCP_ESTABLISHED_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
	rust_tcp_established_test_reset();
#endif
	for (index = 0; index < TCP_ESTABLISHED_WORKERS; index++) {
		workers[index].socket = tcp_established_socket(test);
		atomic_set(&workers[index].errors, 0);
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, tcp_established_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}
	for (index = 0; index < TCP_ESTABLISHED_WORKERS; index++) {
		unsigned long remaining;

		remaining = wait_for_completion_timeout(&workers[index].done,
							timeout);
		KUNIT_ASSERT_TRUE(test, remaining);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
	TCP_ESTABLISHED_EXPECT_EVENT(test, TCP_ESTABLISHED_WORKERS,
				     RUST_TCP_ESTABLISHED_EVENT_PREDICTED);
	TCP_ESTABLISHED_EXPECT_EVENT(test, TCP_ESTABLISHED_WORKERS,
				     RUST_TCP_ESTABLISHED_EVENT_FAST_ACK);
	TCP_ESTABLISHED_EXPECT_EVENT(test, 0, RUST_TCP_ESTABLISHED_EVENT_DROP);
	rust_tcp_established_test_reset();
#endif
}

static struct kunit_case tcp_established_test_cases[] = {
	KUNIT_CASE(tcp_established_fast_ack),
	KUNIT_CASE(tcp_established_fast_data),
	KUNIT_CASE(tcp_established_checksum_failure),
	KUNIT_CASE(tcp_established_invalid_flags),
	KUNIT_CASE(tcp_established_header_too_small),
	KUNIT_CASE(tcp_established_slow_ack),
#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT
	KUNIT_CASE(tcp_established_failure_injection),
#endif
	KUNIT_CASE(tcp_established_concurrent),
	{}
};

static int tcp_established_suite_init(struct kunit *test)
{
	int ret;

	rtnl_lock();
	ret = dev_open(init_net.loopback_dev, NULL);
	rtnl_unlock();
	return ret;
}

static struct kunit_suite tcp_established_test_suite = {
	.name = "tcp_established_input",
	.init = tcp_established_suite_init,
	.test_cases = tcp_established_test_cases,
};

kunit_test_suite(tcp_established_test_suite);

MODULE_DESCRIPTION("KUnit tests for TCP established receive input");
MODULE_LICENSE("GPL");
