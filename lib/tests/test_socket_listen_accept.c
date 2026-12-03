// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/in.h>
#include <linux/net.h>
#include <linux/netdevice.h>
#include <linux/rtnetlink.h>
#include <linux/socket.h>
#include <linux/socket-listen-accept-rust.h>
#include <linux/workqueue.h>
#include <net/inet_connection_sock.h>
#include <net/inet_common.h>
#include <net/inet_hashtables.h>
#include <net/ip.h>
#include <net/net_namespace.h>
#include <net/route.h>
#include <net/sock.h>
#include <net/tcp.h>

#define LISTEN_ACCEPT_TEST_TIMEOUT (20 * HZ)
#define LISTEN_ACCEPT_TEST_WORKERS 4
#define LISTEN_ACCEPT_TEST_CYCLES 3
#define LISTEN_ACCEPT_TEST_CLIENT_SEQ 0x12345678U

struct listen_accept_test_worker {
	struct completion done;
	struct work_struct work;
	struct kunit *test;
	atomic_t errors;
};

struct listen_accept_test_packet {
	struct sk_buff *skb;
	struct rtable *rt;
};

static void listen_accept_test_release_socket(void *data)
{
	struct socket *sock = data;

	sock_release(sock);
}

static void listen_accept_test_drop_socket(void *data)
{
	struct socket *sock = data;

	if (sock)
		sock_release(sock);
}

static struct socket *listen_accept_test_socket(struct kunit *test, int type,
						int protocol, bool action)
{
	struct socket *sock = NULL;
	int error;

	error = sock_create_kern(&init_net, AF_INET, type, protocol, &sock);
	KUNIT_ASSERT_EQ(test, 0, error);
	KUNIT_ASSERT_NOT_NULL(test, sock);
	if (action) {
		/* clang-format off */
		error = kunit_add_action(test,
					 listen_accept_test_release_socket, sock);
		/* clang-format on */
		KUNIT_ASSERT_EQ(test, 0, error);
	}
	return sock;
}

static int listen_accept_test_bind_listener(struct socket *sock)
{
	struct sockaddr_in address = {
		.sin_family = AF_INET,
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};

	return kernel_bind(sock, (struct sockaddr_unsized *)&address,
			   sizeof(address));
}

static __be16 listen_accept_test_port(struct kunit *test, struct socket *sock)
{
	struct sockaddr_in address;
	int length;

	memset(&address, 0, sizeof(address));
	length = kernel_getsockname(sock, (struct sockaddr *)&address);
	KUNIT_ASSERT_EQ(test, sizeof(address), length);
	KUNIT_EXPECT_EQ(test, AF_INET, address.sin_family);
	KUNIT_EXPECT_EQ(test, htonl(INADDR_LOOPBACK), address.sin_addr.s_addr);
	KUNIT_ASSERT_NE(test, 0, address.sin_port);
	return address.sin_port;
}

static struct socket *listen_accept_test_listener(struct kunit *test,
						  int backlog, bool action,
						  __be16 *port)
{
	struct socket *sock;

	sock = listen_accept_test_socket(test, SOCK_STREAM, IPPROTO_TCP,
					 action);
	KUNIT_ASSERT_EQ(test, 0, listen_accept_test_bind_listener(sock));
	KUNIT_ASSERT_EQ(test, 0, kernel_listen(sock, backlog));
	*port = listen_accept_test_port(test, sock);
	return sock;
}

#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
static struct listen_accept_test_packet
listen_accept_test_build_packet(__be32 saddr, __be32 daddr, __be16 sport,
				__be16 dport, u32 seq, u32 ack_seq, bool syn,
				bool ack)
{
	struct listen_accept_test_packet packet = {};
	struct flowi4 fl4 = {
		.daddr = daddr,
		.saddr = saddr,
		.flowi4_proto = IPPROTO_TCP,
		.fl4_sport = sport,
		.fl4_dport = dport,
	};
	struct tcphdr *th;
	struct iphdr *iph;

	packet.skb =
		alloc_skb(MAX_HEADER + sizeof(*iph) + sizeof(*th), GFP_KERNEL);
	if (!packet.skb)
		return packet;

	skb_reserve(packet.skb, MAX_HEADER);
	iph = skb_put(packet.skb, sizeof(*iph));
	th = skb_put(packet.skb, sizeof(*th));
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
	th->seq = htonl(seq);
	th->ack_seq = htonl(ack_seq);
	th->doff = sizeof(*th) / 4;
	th->syn = syn;
	th->ack = ack;
	th->check = tcp_v4_check(sizeof(*th), saddr, daddr,
				 csum_partial(th, sizeof(*th), 0));

	skb_reset_network_header(packet.skb);
	skb_set_transport_header(packet.skb, sizeof(*iph));
	TCP_SKB_CB(packet.skb)->seq = seq;
	TCP_SKB_CB(packet.skb)->end_seq = seq + syn;
	TCP_SKB_CB(packet.skb)->ack_seq = ack_seq;
	TCP_SKB_CB(packet.skb)->tcp_flags = tcp_flags_ntohs(th);
	TCP_SKB_CB(packet.skb)->ip_dsfield = ipv4_get_dsfield(iph);

	packet.skb->protocol = htons(ETH_P_IP);
	packet.skb->dev = init_net.loopback_dev;
	packet.skb->skb_iif = LOOPBACK_IFINDEX;
	packet.skb->pkt_type = PACKET_HOST;
	packet.skb->ip_summed = CHECKSUM_UNNECESSARY;

	packet.rt = ip_route_output_key(&init_net, &fl4);
	if (IS_ERR(packet.rt)) {
		kfree_skb(packet.skb);
		packet.skb = NULL;
		packet.rt = NULL;
		return packet;
	}
	skb_dst_set(packet.skb, &packet.rt->dst);
	return packet;
}

static int
listen_accept_test_send_packet(struct listen_accept_test_packet packet)
{
	int error;

	if (!packet.skb)
		return -ENOMEM;
	rcu_read_lock();
	error = tcp_v4_rcv(packet.skb);
	rcu_read_unlock();
	return error;
}

static struct sock *listen_accept_test_find_request(struct sock *listener)
{
	struct inet_hashinfo *hashinfo = init_net.ipv4.tcp_death_row.hashinfo;
	struct sock *request = NULL;
	unsigned int bucket;

	rcu_read_lock();
	for (bucket = 0; bucket <= hashinfo->ehash_mask; bucket++) {
		struct inet_ehash_bucket *head = &hashinfo->ehash[bucket];
		const struct hlist_nulls_node *node;
		struct sock *sk;

		sk_nulls_for_each_rcu(sk, node, &head->chain) {
			struct request_sock *req;

			if (READ_ONCE(sk->sk_state) != TCP_NEW_SYN_RECV)
				continue;
			req = inet_reqsk(sk);
			if (req->rsk_listener != listener)
				continue;
			if (refcount_inc_not_zero(&sk->sk_refcnt)) {
				request = sk;
				break;
			}
		}
		if (request)
			break;
	}
	rcu_read_unlock();
	return request;
}

static int listen_accept_test_send_syn(struct socket *listener, __be16 port,
				       __be16 sport, __be32 saddr,
				       u32 *server_isn)
{
	struct listen_accept_test_packet packet;
	struct sock *request = NULL;
	struct request_sock *req;
	__be32 daddr = htonl(INADDR_LOOPBACK);
	int error;

	packet = listen_accept_test_build_packet(saddr, daddr, sport, port,
						 LISTEN_ACCEPT_TEST_CLIENT_SEQ,
						 0, true, false);
	error = listen_accept_test_send_packet(packet);
	if (error)
		return error;
	if (inet_csk_reqsk_queue_len(listener->sk) <= 0)
		return -EAGAIN;

	request = listen_accept_test_find_request(listener->sk);
	if (!request)
		return -ENOENT;
	req = inet_reqsk(request);
	if (request->sk_state != TCP_NEW_SYN_RECV) {
		sock_put(request);
		return -EINVAL;
	}
	*server_isn = tcp_rsk(req)->snt_isn;
	sock_put(request);
	return 0;
}

static int listen_accept_test_send_ack(__be16 port, __be16 sport, __be32 saddr,
				       u32 server_isn)
{
	struct listen_accept_test_packet packet;
	__be32 daddr = htonl(INADDR_LOOPBACK);

	/* clang-format off */
	packet = listen_accept_test_build_packet(saddr, daddr, sport, port,
						 LISTEN_ACCEPT_TEST_CLIENT_SEQ + 1,
						 server_isn + 1, false, true);
	/* clang-format on */
	return listen_accept_test_send_packet(packet);
}
#endif

static int listen_accept_test_establish(struct socket *listener, __be16 port,
					__be16 sport, __be32 saddr)
{
#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY
	u32 server_isn;
	int error;

	error = listen_accept_test_send_syn(listener, port, sport, saddr,
					    &server_isn);
	if (error)
		return error;
	return listen_accept_test_send_ack(port, sport, saddr, server_isn);
#else
	struct inet_request_sock *ireq;
	struct request_sock *req;
	struct sock *child;

	req = inet_reqsk_alloc(&tcp_request_sock_ops, listener->sk, true);
	if (!req)
		return -ENOMEM;

	ireq = inet_rsk(req);
	ireq->ir_loc_addr = htonl(INADDR_LOOPBACK);
	ireq->ir_rmt_addr = saddr;
	ireq->ir_num = ntohs(port);
	ireq->ir_rmt_port = sport;
	ireq->ir_iif = LOOPBACK_IFINDEX;

	child = inet_csk_clone_lock(listener->sk, req, GFP_KERNEL);
	if (!child) {
		reqsk_free(req);
		return -ENOMEM;
	}
	bh_unlock_sock(child);
	inet_sk(child)->inet_num = 0;
	inet_sk(child)->inet_sport = 0;
	inet_sk_set_state(child, TCP_ESTABLISHED);
	tcp_sk(child)->repair = 1;
	tcp_sk(child)->mss_cache = TCP_MSS_DEFAULT;
	tcp_sk(child)->rcv_wnd = TCP_MSS_DEFAULT;
	inet_csk(child)->icsk_ack.rcv_mss = TCP_MSS_DEFAULT;

	tcp_rsk(req)->tfo_listener = false;
	refcount_set(&req->rsk_refcnt, 1);
	if (!inet_csk_reqsk_queue_add(listener->sk, req, child)) {
		reqsk_free(req);
		sock_put(child);
		return -ECONNABORTED;
	}
	return 0;
#endif
}

static void listen_accept_test_wait_backlog(struct kunit *test,
					    struct socket *listener,
					    int expected)
{
	unsigned int attempt;

	for (attempt = 0; attempt < 200; attempt++) {
		if (READ_ONCE(listener->sk->sk_ack_backlog) >= expected)
			return;
		usleep_range(2000, 5000);
	}
	KUNIT_FAIL(test, "accept queue did not reach %d entries", expected);
}

static void listen_accept_test_backlog(struct kunit *test)
{
	struct socket *datagram;
	struct socket *listener;

	listener =
		listen_accept_test_socket(test, SOCK_STREAM, IPPROTO_TCP, true);
	KUNIT_ASSERT_EQ(test, 0, listen_accept_test_bind_listener(listener));
	KUNIT_EXPECT_EQ(test, 0, __sys_listen_socket(listener, INT_MAX));
	KUNIT_EXPECT_EQ(test, TCP_LISTEN, listener->sk->sk_state);
	KUNIT_EXPECT_LE(test, listener->sk->sk_max_ack_backlog,
			READ_ONCE(init_net.core.sysctl_somaxconn));

	KUNIT_EXPECT_EQ(test, 0, kernel_listen(listener, 2));
	KUNIT_EXPECT_EQ(test, 2, listener->sk->sk_max_ack_backlog);
	KUNIT_EXPECT_EQ(test, 0, inet_listen(listener, 3));
	KUNIT_EXPECT_EQ(test, 3, listener->sk->sk_max_ack_backlog);

	datagram = listen_accept_test_socket(test, SOCK_DGRAM, 0, true);
	KUNIT_EXPECT_EQ(test, -EOPNOTSUPP, kernel_listen(datagram, 1));
}

static void listen_accept_test_accept_queue(struct kunit *test)
{
	struct socket *child = NULL;
	struct socket *listener;
	struct sock *lookup;
	__be16 port;

	listener = listen_accept_test_listener(test, 8, true, &port);
	lookup = inet_lookup_listener(&init_net, NULL, 0,
				      htonl(INADDR_LOOPBACK), htons(40000),
				      htonl(INADDR_LOOPBACK), port, 0, 0);
	KUNIT_EXPECT_PTR_EQ(test, listener->sk, lookup);
#if defined(CONFIG_RUST_SOCKET_LISTEN_ACCEPT) && \
	defined(CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST)
	rust_listen_accept_test_reset();
#endif
	KUNIT_ASSERT_EQ(test, 0,
			listen_accept_test_establish(listener, port,
						     htons(40000),
						     htonl(0x7f000002)));
	listen_accept_test_wait_backlog(test, listener, 1);
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(listener->sk->sk_ack_backlog));
	KUNIT_EXPECT_EQ(test, 0, inet_csk_reqsk_queue_len(listener->sk));

	KUNIT_EXPECT_EQ(test, 0, kernel_accept(listener, &child, O_NONBLOCK));
	KUNIT_ASSERT_NOT_NULL(test, child);
	KUNIT_EXPECT_EQ(test, 0,
			kunit_add_action(test,
					 listen_accept_test_release_socket,
					 child));
	KUNIT_EXPECT_EQ(test, SS_CONNECTED, child->state);
	KUNIT_EXPECT_EQ(test, TCP_ESTABLISHED, child->sk->sk_state);
	KUNIT_EXPECT_EQ(test, 0, listener->sk->sk_ack_backlog);
	KUNIT_EXPECT_EQ(test, 0, inet_csk_reqsk_queue_len(listener->sk));
}

static void listen_accept_test_empty_cleanup(struct kunit *test)
{
	struct socket *child = NULL;
	struct socket *listener;
	__be16 port;
	int error;

	listener = listen_accept_test_listener(test, 2, true, &port);
	error = kernel_accept(listener, &child, O_NONBLOCK);
	KUNIT_EXPECT_EQ(test, -EAGAIN, error);
	KUNIT_EXPECT_NULL(test, child);
	KUNIT_EXPECT_EQ(test, TCP_LISTEN, listener->sk->sk_state);
	KUNIT_EXPECT_EQ(test, 0, listener->sk->sk_ack_backlog);
}

static void listen_accept_test_fastopen_listener(struct kunit *test)
{
	struct socket *listener;
	struct sockaddr_in local;
	__be16 port;
	int length;
	int fastopen;
	int saved;
	int error;
	int max_qlen;
	struct request_sock_queue *queue;

	listener =
		listen_accept_test_socket(test, SOCK_STREAM, IPPROTO_TCP, true);
	KUNIT_ASSERT_EQ(test, 0, listen_accept_test_bind_listener(listener));
	saved = READ_ONCE(init_net.ipv4.sysctl_tcp_fastopen);
	fastopen = TFO_SERVER_ENABLE | TFO_SERVER_WO_SOCKOPT1;
	WRITE_ONCE(init_net.ipv4.sysctl_tcp_fastopen, fastopen);
	error = kernel_listen(listener, 4);
	memset(&local, 0, sizeof(local));
	length = kernel_getsockname(listener, (struct sockaddr *)&local);
	port = local.sin_port;
	WRITE_ONCE(init_net.ipv4.sysctl_tcp_fastopen, saved);

	KUNIT_EXPECT_EQ(test, 0, error);
	KUNIT_EXPECT_EQ(test, sizeof(local), length);
	KUNIT_ASSERT_NE(test, 0, port);
	queue = &inet_csk(listener->sk)->icsk_accept_queue;
	max_qlen = READ_ONCE(queue->fastopenq.max_qlen);
	KUNIT_EXPECT_GT(test, max_qlen, 0);
}

static void listen_accept_test_listener_close(struct kunit *test)
{
	struct socket *listener;
	__be16 port;
	int index;

	listener = listen_accept_test_listener(test, 8, false, &port);
	for (index = 0; index < 3; index++) {
		/* clang-format off */
		int result = listen_accept_test_establish(listener, port,
							  htons(40000 + index),
							  htonl(0x7f000002 + index));
		/* clang-format on */

		KUNIT_ASSERT_EQ(test, 0, result);
	}
	listen_accept_test_wait_backlog(test, listener, 3);

	KUNIT_EXPECT_EQ(test, 3, listener->sk->sk_ack_backlog);
	sock_release(listener);
}

#if defined(CONFIG_RUST_SOCKET_LISTEN_ACCEPT) && \
	defined(CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST)
static void listen_accept_test_queue_full(struct kunit *test)
{
	struct sk_buff skb = {};
	struct socket *listener;
	bool want_cookie = false;
	u32 isn = 0;
	u8 syncookies = 0;
	__be16 port;
	int saved;
	int max;

	listener = listen_accept_test_listener(test, 4, true, &port);
	saved = READ_ONCE(init_net.ipv4.sysctl_tcp_syncookies);
	WRITE_ONCE(init_net.ipv4.sysctl_tcp_syncookies, 0);
	max = READ_ONCE(listener->sk->sk_max_ack_backlog);
	WRITE_ONCE(listener->sk->sk_ack_backlog, max + 1);

	KUNIT_EXPECT_NE(test, 0,
			tcp_conn_request_admission(listener->sk, &skb, "test",
						   &want_cookie, &isn,
						   &syncookies));
	KUNIT_EXPECT_FALSE(test, want_cookie);

	WRITE_ONCE(listener->sk->sk_ack_backlog, 0);
	KUNIT_EXPECT_EQ(test, 0,
			tcp_conn_request_admission(listener->sk, &skb, "test",
						   &want_cookie, &isn,
						   &syncookies));
	WRITE_ONCE(init_net.ipv4.sysctl_tcp_syncookies, saved);
	KUNIT_EXPECT_EQ(test, 0, syncookies);
}

static int listen_accept_test_failure_call(struct kunit *test,
					   unsigned int stage)
{
	struct sk_buff skb = {};
	struct socket *socket;
	bool want_cookie = false;
	struct socket newsock = {};
	struct proto_accept_arg arg = {};
	struct socket *child = NULL;
	u32 isn = 0, server_isn;
	u8 syncookies = 0;
	__be16 port;
	int saved;
	int error;

	switch (stage) {
	case RUST_LISTEN_ACCEPT_TEST_GENERIC_LISTEN_ENTRY:
	case RUST_LISTEN_ACCEPT_TEST_GENERIC_LISTEN_SECURITY:
	case RUST_LISTEN_ACCEPT_TEST_GENERIC_LISTEN_OPS:
		socket = listen_accept_test_socket(test, SOCK_STREAM,
						   IPPROTO_TCP, true);
		rust_listen_accept_test_fail_next(stage);
		return __sys_listen_socket(socket, 2);
	case RUST_LISTEN_ACCEPT_TEST_KERNEL_LISTEN_OPS:
		socket = listen_accept_test_socket(test, SOCK_STREAM,
						   IPPROTO_TCP, true);
		rust_listen_accept_test_fail_next(stage);
		return kernel_listen(socket, 2);
	case RUST_LISTEN_ACCEPT_TEST_KERNEL_ACCEPT_ALLOCATE:
	case RUST_LISTEN_ACCEPT_TEST_KERNEL_ACCEPT_OPS:
		socket = listen_accept_test_listener(test, 2, true, &port);
		rust_listen_accept_test_fail_next(stage);
		return kernel_accept(socket, &child, O_NONBLOCK);
	case RUST_LISTEN_ACCEPT_TEST_ACCEPT_ENTRY:
	case RUST_LISTEN_ACCEPT_TEST_ACCEPT_STATE:
	case RUST_LISTEN_ACCEPT_TEST_ACCEPT_WAIT:
		socket = listen_accept_test_listener(test, 2, true, &port);
		rust_listen_accept_test_fail_next(stage);
		return kernel_accept(socket, &child, O_NONBLOCK);
	case RUST_LISTEN_ACCEPT_TEST_ACCEPT_DEQUEUE:
	case RUST_LISTEN_ACCEPT_TEST_ACCEPT_TFO:
	case RUST_LISTEN_ACCEPT_TEST_ACCEPT_RELEASE:
		socket = listen_accept_test_listener(test, 2, true, &port);
		error = listen_accept_test_establish(socket, port, htons(42000),
						     htonl(0x7f000002));
		KUNIT_ASSERT_EQ(test, 0, error);
		listen_accept_test_wait_backlog(test, socket, 1);
		rust_listen_accept_test_fail_next(stage);
		error = kernel_accept(socket, &child, O_NONBLOCK);
		KUNIT_EXPECT_NULL(test, child);
		if (stage == RUST_LISTEN_ACCEPT_TEST_ACCEPT_DEQUEUE)
			KUNIT_EXPECT_EQ(test, 1, socket->sk->sk_ack_backlog);
		else
			KUNIT_EXPECT_EQ(test, 0, socket->sk->sk_ack_backlog);
		return error;
	case RUST_LISTEN_ACCEPT_TEST_INET_LISTEN_ENTRY:
	case RUST_LISTEN_ACCEPT_TEST_INET_LISTEN_STATE:
	case RUST_LISTEN_ACCEPT_TEST_INET_LISTEN_CORE:
	case RUST_LISTEN_ACCEPT_TEST_INET_LISTEN_BACKLOG:
	case RUST_LISTEN_ACCEPT_TEST_INET_LISTEN_FASTOPEN:
	case RUST_LISTEN_ACCEPT_TEST_INET_LISTEN_START:
	case RUST_LISTEN_ACCEPT_TEST_INET_LISTEN_BPF:
		socket = listen_accept_test_socket(test, SOCK_STREAM,
						   IPPROTO_TCP, true);
		rust_listen_accept_test_fail_next(stage);
		return inet_listen(socket, 2);
	case RUST_LISTEN_ACCEPT_TEST_LISTEN_START_ULP:
	case RUST_LISTEN_ACCEPT_TEST_LISTEN_START_QUEUE:
	case RUST_LISTEN_ACCEPT_TEST_LISTEN_START_DELACK:
	case RUST_LISTEN_ACCEPT_TEST_LISTEN_START_STATE:
	case RUST_LISTEN_ACCEPT_TEST_LISTEN_START_PORT:
	case RUST_LISTEN_ACCEPT_TEST_LISTEN_START_HASH:
		socket = listen_accept_test_socket(test, SOCK_STREAM,
						   IPPROTO_TCP, true);
		rust_listen_accept_test_fail_next(stage);
		lock_sock(socket->sk);
		error = inet_csk_listen_start(socket->sk);
		release_sock(socket->sk);
		return error;
	case RUST_LISTEN_ACCEPT_TEST_INET_ACCEPT_ENTRY:
	case RUST_LISTEN_ACCEPT_TEST_INET_ACCEPT_PROTOCOL:
		socket = listen_accept_test_listener(test, 2, true, &port);
		rust_listen_accept_test_fail_next(stage);
		return inet_accept(socket, &newsock, &arg);
	case RUST_LISTEN_ACCEPT_TEST_INET_ACCEPT_CHILD_LOCK:
	case RUST_LISTEN_ACCEPT_TEST_INET_ACCEPT_MEMCG:
	case RUST_LISTEN_ACCEPT_TEST_INET_ACCEPT_STATE:
	case RUST_LISTEN_ACCEPT_TEST_INET_ACCEPT_GRAFT:
		socket = listen_accept_test_listener(test, 2, true, &port);
		error = listen_accept_test_establish(socket, port, htons(42001),
						     htonl(0x7f000002));
		KUNIT_ASSERT_EQ(test, 0, error);
		listen_accept_test_wait_backlog(test, socket, 1);
		rust_listen_accept_test_fail_next(stage);
		error = kernel_accept(socket, &child, O_NONBLOCK);
		KUNIT_EXPECT_NULL(test, child);
		KUNIT_EXPECT_EQ(test, 0, socket->sk->sk_ack_backlog);
		return error;
	case RUST_LISTEN_ACCEPT_TEST_QUEUE_ADD_ENTRY:
	case RUST_LISTEN_ACCEPT_TEST_QUEUE_ADD_LISTENER:
		__be16 client_port = htons(42002);
		__be32 client_addr = htonl(0x7f000002);

		socket = listen_accept_test_listener(test, 2, true, &port);
		error = listen_accept_test_send_syn(socket, port, htons(42002),
						    htonl(0x7f000002),
						    &server_isn);
		KUNIT_ASSERT_EQ(test, 0, error);
		rust_listen_accept_test_fail_next(stage);
		error = listen_accept_test_send_ack(port, client_port,
						    client_addr, server_isn);
		KUNIT_EXPECT_EQ(test, 0, error);
		KUNIT_EXPECT_EQ(test, 0, socket->sk->sk_ack_backlog);
		KUNIT_EXPECT_EQ(test, 0, inet_csk_reqsk_queue_len(socket->sk));
		return error;
	case RUST_LISTEN_ACCEPT_TEST_LISTEN_STOP_ENTRY:
	case RUST_LISTEN_ACCEPT_TEST_LISTEN_STOP_LOOP:
	case RUST_LISTEN_ACCEPT_TEST_LISTEN_STOP_MIGRATE:
	case RUST_LISTEN_ACCEPT_TEST_LISTEN_STOP_FASTOPEN:
		socket = listen_accept_test_listener(test, 8, true, &port);
		for (error = 0; error < 3; error++) {
			/* clang-format off */
			int result = listen_accept_test_establish(socket, port,
								  htons(42100 + error),
								  htonl(0x7f000002 + error));
			/* clang-format on */

			KUNIT_ASSERT_EQ(test, 0, result);
		}
		listen_accept_test_wait_backlog(test, socket, 3);
		rust_listen_accept_test_fail_next(stage);
		lock_sock(socket->sk);
		inet_sk_set_state(socket->sk, TCP_CLOSE);
		inet_csk_listen_stop(socket->sk);
		if (stage == RUST_LISTEN_ACCEPT_TEST_LISTEN_STOP_ENTRY ||
		    stage == RUST_LISTEN_ACCEPT_TEST_LISTEN_STOP_LOOP)
			KUNIT_EXPECT_EQ(test, 3, socket->sk->sk_ack_backlog);
		else
			KUNIT_EXPECT_EQ(test, 0, socket->sk->sk_ack_backlog);
		inet_sk_set_state(socket->sk, TCP_LISTEN);
		release_sock(socket->sk);
		return 0;
	case RUST_LISTEN_ACCEPT_TEST_REQUEST_ADMISSION_ENTRY:
	case RUST_LISTEN_ACCEPT_TEST_REQUEST_ADMISSION_SYNCCOOKIES:
	case RUST_LISTEN_ACCEPT_TEST_REQUEST_ADMISSION_QUEUE:
	case RUST_LISTEN_ACCEPT_TEST_REQUEST_ADMISSION_ACCEPTQ:
		socket = listen_accept_test_listener(test, 2, true, &port);
		saved = READ_ONCE(init_net.ipv4.sysctl_tcp_syncookies);
		if (stage == RUST_LISTEN_ACCEPT_TEST_REQUEST_ADMISSION_QUEUE)
			WRITE_ONCE(init_net.ipv4.sysctl_tcp_syncookies, 2);
		rust_listen_accept_test_fail_next(stage);
		error = tcp_conn_request_admission(socket->sk, &skb, "test",
						   &want_cookie, &isn,
						   &syncookies);
		WRITE_ONCE(init_net.ipv4.sysctl_tcp_syncookies, saved);
		return error;
	case RUST_LISTEN_ACCEPT_TEST_SYNCCOOKIE_ENTRY:
	case RUST_LISTEN_ACCEPT_TEST_SYNCCOOKIE_FLOOD:
	case RUST_LISTEN_ACCEPT_TEST_SYNCCOOKIE_ACCEPTQ:
		socket = listen_accept_test_listener(test, 2, true, &port);
		saved = READ_ONCE(init_net.ipv4.sysctl_tcp_syncookies);
		if (stage != RUST_LISTEN_ACCEPT_TEST_SYNCCOOKIE_ENTRY)
			WRITE_ONCE(init_net.ipv4.sysctl_tcp_syncookies, 2);
		rust_listen_accept_test_fail_next(stage);
		error = tcp_get_syncookie_mss(&tcp_request_sock_ops,
					      &tcp_request_sock_ipv4_ops,
					      socket->sk, NULL);
		WRITE_ONCE(init_net.ipv4.sysctl_tcp_syncookies, saved);
		return error;
	default:
		KUNIT_FAIL(test, "unknown failure stage %u", stage);
		return 0;
	}
}

static void listen_accept_test_failure_injection(struct kunit *test)
{
	unsigned int stage;

	for (stage = 0; stage < RUST_LISTEN_ACCEPT_TEST_STAGE_COUNT; stage++) {
		unsigned int expected_count;
		int expected;
		int error;

		rust_listen_accept_test_reset();
		error = listen_accept_test_failure_call(test, stage);
		if (stage <= RUST_LISTEN_ACCEPT_TEST_INET_ACCEPT_GRAFT)
			expected = -EIO;
		else if (stage <= RUST_LISTEN_ACCEPT_TEST_LISTEN_STOP_FASTOPEN)
			expected = 0;
		else if (stage <=
			 RUST_LISTEN_ACCEPT_TEST_REQUEST_ADMISSION_ACCEPTQ)
			expected = 1;
		else
			expected = 0;
		expected_count =
			stage == RUST_LISTEN_ACCEPT_TEST_LISTEN_STOP_MIGRATE ?
				3 :
				1;
		KUNIT_EXPECT_EQ_MSG(test, expected, error, "stage=%u", stage);
		KUNIT_EXPECT_EQ_MSG(test, expected_count,
				    rust_listen_accept_test_count(stage),
				    "stage=%u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1,
				    rust_listen_accept_test_failure_count(),
				    "stage=%u", stage);
		rust_listen_accept_test_reset();
	}
}
#endif

static void listen_accept_test_worker(struct work_struct *work)
{
	struct listen_accept_test_worker *worker =
		container_of(work, struct listen_accept_test_worker, work);
	unsigned int index;

	for (index = 0; index < LISTEN_ACCEPT_TEST_CYCLES; index++) {
		struct sockaddr_in address = {
			.sin_family = AF_INET,
			.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
		};
		struct sockaddr_in local;
		struct socket *child = NULL;
		struct socket *server = NULL;
		int length;
		int error;

		error = sock_create_kern(&init_net, AF_INET, SOCK_STREAM,
					 IPPROTO_TCP, &server);
		if (error)
			goto error;
		error = kernel_bind(server, (struct sockaddr_unsized *)&address,
				    sizeof(address));
		if (error)
			goto error;
		error = kernel_listen(server, 4);
		if (error)
			goto error;
		memset(&local, 0, sizeof(local));
		length = kernel_getsockname(server, (struct sockaddr *)&local);
		if (length != sizeof(local) || !local.sin_port)
			goto error;

		/* clang-format off */
		error = listen_accept_test_establish(server, local.sin_port,
						     htons(41000 + index * 4 +
							   (atomic_read(&worker->errors) & 3)),
						     htonl(0x7f000002));
		/* clang-format on */
		if (error)
			goto error;

		for (length = 0; length < 200; length++) {
			if (READ_ONCE(server->sk->sk_ack_backlog))
				break;
			usleep_range(2000, 5000);
		}
		error = kernel_accept(server, &child, O_NONBLOCK);
		if (error)
			goto error;
		if (!child || child->sk->sk_state != TCP_ESTABLISHED)
			goto error;

		sock_release(child);
		sock_release(server);
		continue;
error:
		listen_accept_test_drop_socket(child);
		listen_accept_test_drop_socket(server);
		atomic_inc(&worker->errors);
	}

	complete(&worker->done);
}

static void listen_accept_test_concurrent(struct kunit *test)
{
	struct listen_accept_test_worker
		workers[LISTEN_ACCEPT_TEST_WORKERS] = {};
	const unsigned long case_timeout = LISTEN_ACCEPT_TEST_TIMEOUT;
	unsigned int index;
	unsigned long timeout;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].test = test;
		INIT_WORK(&workers[index].work, listen_accept_test_worker);
		KUNIT_ASSERT_TRUE(test, schedule_work(&workers[index].work));
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		timeout = wait_for_completion_timeout(&workers[index].done,
						      case_timeout);
		KUNIT_EXPECT_TRUE(test, timeout > 0);
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++)
		cancel_work_sync(&workers[index].work);
	for (index = 0; index < ARRAY_SIZE(workers); index++)
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
}

static struct kunit_case listen_accept_test_cases[] = {
	KUNIT_CASE(listen_accept_test_backlog),
	KUNIT_CASE(listen_accept_test_accept_queue),
	KUNIT_CASE(listen_accept_test_empty_cleanup),
	KUNIT_CASE(listen_accept_test_fastopen_listener),
	KUNIT_CASE(listen_accept_test_listener_close),
#if defined(CONFIG_RUST_SOCKET_LISTEN_ACCEPT) && \
	defined(CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST)
	KUNIT_CASE(listen_accept_test_queue_full),
	KUNIT_CASE(listen_accept_test_failure_injection),
#endif
	KUNIT_CASE(listen_accept_test_concurrent),
	{}
};

static int listen_accept_test_suite_init(struct kunit *test)
{
	int error;

	rtnl_lock();
	error = dev_open(init_net.loopback_dev, NULL);
	rtnl_unlock();
	return error;
}

static struct kunit_suite listen_accept_test_suite = {
	.name = "socket_listen_accept",
	.init = listen_accept_test_suite_init,
	.test_cases = listen_accept_test_cases,
};

kunit_test_suite(listen_accept_test_suite);

MODULE_DESCRIPTION("KUnit tests for socket listen and accept state");
MODULE_LICENSE("GPL");
