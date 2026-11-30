// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/in.h>
#include <linux/netdevice.h>
#include <linux/rtnetlink.h>
#include <linux/tcp-state-input-rust.h>
#include <linux/workqueue.h>
#include <net/ip.h>
#include <net/route.h>
#include <net/sock.h>
#include <net/tcp.h>

#define TCP_STATE_WORKERS 4
#define TCP_STATE_TIMEOUT_MS 2000
#define TCP_STATE_SEQ 0x12345678U
#define TCP_STATE_ACK 0x87654321U

#ifdef CONFIG_RUST_TCP_STATE_INPUT
#define TCP_STATE_EXPECT_EVENT(test, expected, event) \
	KUNIT_EXPECT_EQ(test, expected, rust_tcp_state_test_event_count(event))
#endif

struct tcp_state_worker {
	struct work_struct work;
	struct completion done;
	struct socket *socket;
	atomic_t errors;
};

static void tcp_state_release_socket(void *data)
{
	struct socket *socket = data;

	if (socket->sk->sk_state != TCP_LISTEN)
		socket->sk->sk_state = TCP_CLOSE;
	sock_release(socket);
}

static struct socket *tcp_state_socket(struct kunit *test, u8 state)
{
	struct tcp_sock *tp;
	struct socket *socket;
	int ret;

	ret = sock_create_kern(&init_net, AF_INET, SOCK_STREAM, IPPROTO_TCP,
			       &socket);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, tcp_state_release_socket,
					 socket));

	socket->sk->sk_state = state;
	socket->sk->sk_forward_alloc = 1 << 20;
	socket->sk->sk_rcvbuf = 1 << 20;
	socket->sk->sk_rcvlowat = 1;
	tp = tcp_sk(socket->sk);
	inet_csk(socket->sk)->icsk_ack.rcv_mss = 536;
	inet_csk(socket->sk)->icsk_retransmits = 1;
	tp->rcv_nxt = TCP_STATE_SEQ;
	tp->rcv_wup = TCP_STATE_SEQ;
	tp->copied_seq = TCP_STATE_SEQ;
	tp->rcv_wnd = 65535;
	tp->rcv_ssthresh = 65535;
	tp->window_clamp = 65535;
	tp->snd_wnd = 65535;
	tp->max_window = 65535;
	tp->snd_una = TCP_STATE_ACK;
	tp->snd_nxt = TCP_STATE_ACK;
	tp->write_seq = TCP_STATE_ACK;
	tp->tcp_header_len = sizeof(struct tcphdr);
	tp->pred_flags = 0;
	tp->rx_opt.tstamp_ok = 0;
	tp->rx_opt.saw_tstamp = 0;
	return socket;
}

static struct socket *tcp_state_listener(struct kunit *test)
{
	struct sockaddr_in address = {
		.sin_family = AF_INET,
		.sin_addr.s_addr = htonl(INADDR_ANY),
	};
	struct socket *socket;

	socket = tcp_state_socket(test, TCP_CLOSE);
	KUNIT_ASSERT_EQ(test, 0,
			kernel_bind(socket, (struct sockaddr_unsized *)&address,
				    sizeof(address)));
	KUNIT_ASSERT_EQ(test, 0, kernel_listen(socket, 8));
	return socket;
}

static struct sk_buff *tcp_state_build(bool ack, bool rst, bool syn, bool fin,
				       u32 seq, u32 ack_seq,
				       unsigned int payload_len, __be16 dport)
{
	struct flowi4 fl4 = {
		.daddr = htonl(INADDR_LOOPBACK),
		.saddr = htonl(0x7f000002),
		.flowi4_proto = IPPROTO_TCP,
		.fl4_sport = htons(39000),
		.fl4_dport = dport,
	};
	struct sk_buff *skb;
	struct rtable *rt;
	struct tcphdr *th;
	struct iphdr *iph;
	unsigned int tcp_len;

	tcp_len = sizeof(*th) + payload_len;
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
	th->seq = htonl(seq);
	th->ack_seq = htonl(ack_seq);
	th->doff = sizeof(*th) / 4;
	th->ack = ack;
	th->rst = rst;
	th->syn = syn;
	th->fin = fin;
	th->check = tcp_v4_check(tcp_len, iph->saddr, iph->daddr,
				 csum_partial(th, tcp_len, 0));

	skb_reset_network_header(skb);
	skb_set_transport_header(skb, sizeof(*iph));
	TCP_SKB_CB(skb)->seq = seq;
	TCP_SKB_CB(skb)->end_seq = seq + syn + fin + payload_len;
	TCP_SKB_CB(skb)->ack_seq = ack_seq;
	TCP_SKB_CB(skb)->tcp_flags = tcp_flags_ntohs(th);
	TCP_SKB_CB(skb)->ip_dsfield = ipv4_get_dsfield(iph);
	TCP_SKB_CB(skb)->sacked = 0;

	skb->protocol = htons(ETH_P_IP);
	skb->dev = init_net.loopback_dev;
	skb->skb_iif = LOOPBACK_IFINDEX;
	skb->pkt_type = PACKET_HOST;
	skb->ip_summed = CHECKSUM_UNNECESSARY;

	rt = ip_route_output_key(&init_net, &fl4);
	if (IS_ERR(rt)) {
		kfree_skb(skb);
		return NULL;
	}
	skb_dst_set(skb, &rt->dst);
	__skb_pull(skb, sizeof(*iph));
	return skb;
}

static enum skb_drop_reason
tcp_state_deliver(struct sock *sk, struct sk_buff *skb, bool lock_socket)
{
	enum skb_drop_reason reason;

	local_bh_disable();
	if (lock_socket)
		bh_lock_sock_nested(sk);
	reason = tcp_rcv_state_process(sk, skb);
	if (lock_socket)
		bh_unlock_sock(sk);
	local_bh_enable();

	if (reason)
		kfree_skb(skb);
	return reason;
}

static void tcp_state_close_drop(struct kunit *test)
{
	struct socket *socket;
	struct sk_buff *skb;
	enum skb_drop_reason reason;

	socket = tcp_state_socket(test, TCP_CLOSE);
	skb = tcp_state_build(true, false, false, false, TCP_STATE_SEQ,
			      TCP_STATE_ACK, 0, htons(39001));
	KUNIT_ASSERT_NOT_NULL(test, skb);
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	rust_tcp_state_test_reset();
#endif
	reason = tcp_state_deliver(socket->sk, skb, true);
	KUNIT_EXPECT_EQ(test, 0, reason);
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	TCP_STATE_EXPECT_EVENT(test, 1, RUST_TCP_STATE_EVENT_CLOSE);
	TCP_STATE_EXPECT_EVENT(test, 1, RUST_TCP_STATE_EVENT_DROP);
	KUNIT_EXPECT_EQ(test, SKB_DROP_REASON_TCP_CLOSE,
			rust_tcp_state_test_last_reason());
	rust_tcp_state_test_reset();
#endif
}

static void tcp_state_listen_ack(struct kunit *test)
{
	struct socket *listener;
	struct sk_buff *skb;
	enum skb_drop_reason reason;

	listener = tcp_state_listener(test);
	skb = tcp_state_build(true, false, false, false, TCP_STATE_SEQ,
			      TCP_STATE_ACK, 0,
			      inet_sk(listener->sk)->inet_sport);
	KUNIT_ASSERT_NOT_NULL(test, skb);
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	rust_tcp_state_test_reset();
#endif
	reason = tcp_state_deliver(listener->sk, skb, false);
	KUNIT_EXPECT_EQ(test, SKB_DROP_REASON_TCP_FLAGS, reason);
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	TCP_STATE_EXPECT_EVENT(test, 1, RUST_TCP_STATE_EVENT_LISTEN);
	rust_tcp_state_test_reset();
#endif
}

static void tcp_state_listen_reset(struct kunit *test)
{
	struct socket *listener;
	struct sk_buff *skb;

	listener = tcp_state_listener(test);
	skb = tcp_state_build(false, true, false, false, TCP_STATE_SEQ, 0, 0,
			      inet_sk(listener->sk)->inet_sport);
	KUNIT_ASSERT_NOT_NULL(test, skb);
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	rust_tcp_state_test_reset();
#endif
	KUNIT_EXPECT_EQ(test, 0, tcp_state_deliver(listener->sk, skb, false));
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	TCP_STATE_EXPECT_EVENT(test, 1, RUST_TCP_STATE_EVENT_DROP);
	KUNIT_EXPECT_EQ(test, SKB_DROP_REASON_TCP_RESET,
			rust_tcp_state_test_last_reason());
	rust_tcp_state_test_reset();
#endif
}

static void tcp_state_listen_syn(struct kunit *test)
{
	struct socket *listener;
	struct sk_buff *skb;

	listener = tcp_state_listener(test);
	skb = tcp_state_build(false, false, true, false, TCP_STATE_SEQ, 0, 0,
			      inet_sk(listener->sk)->inet_sport);
	KUNIT_ASSERT_NOT_NULL(test, skb);
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	rust_tcp_state_test_reset();
#endif
	KUNIT_EXPECT_EQ(test, 0, tcp_state_deliver(listener->sk, skb, false));
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	TCP_STATE_EXPECT_EVENT(test, 1, RUST_TCP_STATE_EVENT_CONSUME);
	rust_tcp_state_test_reset();
#endif
}

static void tcp_state_synsent_invalid_ack(struct kunit *test)
{
	struct socket *socket;
	struct sk_buff *skb;

	socket = tcp_state_socket(test, TCP_SYN_SENT);
	skb = tcp_state_build(true, false, true, false, TCP_STATE_SEQ,
			      TCP_STATE_ACK + 1, 0, htons(39001));
	KUNIT_ASSERT_NOT_NULL(test, skb);
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	rust_tcp_state_test_reset();
#endif
	KUNIT_EXPECT_EQ(test, SKB_DROP_REASON_TCP_INVALID_ACK_SEQUENCE,
			tcp_state_deliver(socket->sk, skb, true));
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	TCP_STATE_EXPECT_EVENT(test, 1, RUST_TCP_STATE_EVENT_SYN_SENT);
	rust_tcp_state_test_reset();
#endif
}

static void tcp_state_fin_wait1_data(struct kunit *test)
{
	struct socket *socket;
	struct sk_buff *skb;
	struct tcp_sock *tp;
	const unsigned int payload_len = 32;

	socket = tcp_state_socket(test, TCP_FIN_WAIT1);
	tp = tcp_sk(socket->sk);
	tp->write_seq++;
	skb = tcp_state_build(true, false, false, false, TCP_STATE_SEQ,
			      TCP_STATE_ACK, payload_len, htons(39001));
	KUNIT_ASSERT_NOT_NULL(test, skb);
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	rust_tcp_state_test_reset();
#endif
	KUNIT_EXPECT_EQ(test, 0, tcp_state_deliver(socket->sk, skb, true));
	KUNIT_EXPECT_EQ(test, TCP_STATE_SEQ + payload_len, tp->rcv_nxt);
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	TCP_STATE_EXPECT_EVENT(test, 1, RUST_TCP_STATE_EVENT_FIN_WAIT1);
	TCP_STATE_EXPECT_EVENT(test, 1, RUST_TCP_STATE_EVENT_QUEUED);
	rust_tcp_state_test_reset();
#endif
}

static void tcp_state_established_data(struct kunit *test)
{
	struct socket *socket;
	struct sk_buff *skb;
	struct tcp_sock *tp;
	const unsigned int payload_len = 32;

	socket = tcp_state_socket(test, TCP_ESTABLISHED);
	skb = tcp_state_build(true, false, false, false, TCP_STATE_SEQ,
			      TCP_STATE_ACK, payload_len, htons(39001));
	KUNIT_ASSERT_NOT_NULL(test, skb);
	tp = tcp_sk(socket->sk);
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	rust_tcp_state_test_reset();
#endif
	KUNIT_EXPECT_EQ(test, 0, tcp_state_deliver(socket->sk, skb, true));
	KUNIT_EXPECT_EQ(test, TCP_STATE_SEQ + payload_len, tp->rcv_nxt);
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	TCP_STATE_EXPECT_EVENT(test, 1, RUST_TCP_STATE_EVENT_QUEUED);
	TCP_STATE_EXPECT_EVENT(test, 0, RUST_TCP_STATE_EVENT_DROP);
	rust_tcp_state_test_reset();
#endif
}

#ifdef CONFIG_RUST_TCP_STATE_INPUT
static void tcp_state_failure_injection(struct kunit *test)
{
	struct socket *socket;
	struct sk_buff *skb;

	socket = tcp_state_socket(test, TCP_ESTABLISHED);
	skb = tcp_state_build(true, false, false, false, TCP_STATE_SEQ,
			      TCP_STATE_ACK, 0, htons(39001));
	KUNIT_ASSERT_NOT_NULL(test, skb);
	rust_tcp_state_test_reset();
	rust_tcp_state_test_fail_next(RUST_TCP_STATE_FAIL_STATE);
	KUNIT_EXPECT_EQ(test, 0, tcp_state_deliver(socket->sk, skb, true));
	KUNIT_EXPECT_EQ(test, 1, rust_tcp_state_test_failure_count());
	TCP_STATE_EXPECT_EVENT(test, 1, RUST_TCP_STATE_EVENT_VALIDATE);
	TCP_STATE_EXPECT_EVENT(test, 0, RUST_TCP_STATE_EVENT_ACK);
	TCP_STATE_EXPECT_EVENT(test, 1, RUST_TCP_STATE_EVENT_DROP);
	TCP_STATE_EXPECT_EVENT(test, 0, RUST_TCP_STATE_EVENT_QUEUED);
	rust_tcp_state_test_reset();
}
#endif

static void tcp_state_worker(struct work_struct *work)
{
	struct tcp_state_worker *worker =
		container_of(work, struct tcp_state_worker, work);
	struct sk_buff *skb;
	enum skb_drop_reason reason;

	skb = tcp_state_build(true, false, false, false, TCP_STATE_SEQ,
			      TCP_STATE_ACK, 32, htons(39001));
	if (!skb) {
		atomic_inc(&worker->errors);
		goto out;
	}
	reason = tcp_state_deliver(worker->socket->sk, skb, true);
	if (reason)
		atomic_inc(&worker->errors);

out:
	complete(&worker->done);
}

static void tcp_state_concurrent(struct kunit *test)
{
	struct tcp_state_worker *workers;
	unsigned long timeout = msecs_to_jiffies(TCP_STATE_TIMEOUT_MS);
	unsigned int index;

	workers = kunit_kcalloc(test, TCP_STATE_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	rust_tcp_state_test_reset();
#endif
	for (index = 0; index < TCP_STATE_WORKERS; index++) {
		workers[index].socket = tcp_state_socket(test, TCP_ESTABLISHED);
		atomic_set(&workers[index].errors, 0);
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, tcp_state_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}
	for (index = 0; index < TCP_STATE_WORKERS; index++) {
		unsigned long remaining;

		remaining = wait_for_completion_timeout(&workers[index].done,
							timeout);
		KUNIT_ASSERT_TRUE(test, remaining);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	TCP_STATE_EXPECT_EVENT(test, TCP_STATE_WORKERS,
			       RUST_TCP_STATE_EVENT_QUEUED);
	TCP_STATE_EXPECT_EVENT(test, 0, RUST_TCP_STATE_EVENT_DROP);
	rust_tcp_state_test_reset();
#endif
}

static struct kunit_case tcp_state_test_cases[] = {
	KUNIT_CASE(tcp_state_close_drop),
	KUNIT_CASE(tcp_state_listen_ack),
	KUNIT_CASE(tcp_state_listen_reset),
	KUNIT_CASE(tcp_state_listen_syn),
	KUNIT_CASE(tcp_state_synsent_invalid_ack),
	KUNIT_CASE(tcp_state_fin_wait1_data),
	KUNIT_CASE(tcp_state_established_data),
#ifdef CONFIG_RUST_TCP_STATE_INPUT
	KUNIT_CASE(tcp_state_failure_injection),
#endif
	KUNIT_CASE(tcp_state_concurrent),
	{}
};

static int tcp_state_suite_init(struct kunit *test)
{
	int ret;

	rtnl_lock();
	ret = dev_open(init_net.loopback_dev, NULL);
	rtnl_unlock();
	return ret;
}

static struct kunit_suite tcp_state_test_suite = {
	.name = "tcp_state_input",
	.init = tcp_state_suite_init,
	.test_cases = tcp_state_test_cases,
};

kunit_test_suite(tcp_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for TCP state receive input");
MODULE_LICENSE("GPL");
