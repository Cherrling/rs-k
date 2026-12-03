// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/in.h>
#include <linux/limits.h>
#include <linux/net.h>
#include <linux/netdevice.h>
#include <linux/rtnetlink.h>
#include <linux/skbuff.h>
#include <linux/socket.h>
#include <linux/tcp-retransmit-path-rust.h>
#include <linux/workqueue.h>
#include <net/inet_common.h>
#include <net/net_namespace.h>
#include <net/sock.h>
#include <net/tcp.h>

#define TCP_RETRANS_TEST_TIMEOUT (20 * HZ)
#define TCP_RETRANS_TEST_WORKERS 4
#define TCP_RETRANS_TEST_CYCLES 4

struct tcp_retrans_test_worker {
	struct completion done;
	struct work_struct work;
	atomic_t errors;
};

static void tcp_retrans_test_release_socket(void *data)
{
	struct socket *sock = data;

	sock_release(sock);
}

static struct socket *tcp_retrans_test_socket(struct kunit *test)
{
	struct socket *sock = NULL;
	int error;

	error = sock_create_kern(&init_net, AF_INET, SOCK_STREAM, IPPROTO_TCP,
				 &sock);
	KUNIT_ASSERT_EQ(test, 0, error);
	KUNIT_ASSERT_NOT_NULL(test, sock);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, tcp_retrans_test_release_socket,
					 sock));
	return sock;
}

static struct socket *tcp_retrans_test_connection(struct kunit *test)
{
	struct sockaddr_in address = {
		.sin_family = AF_INET,
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct sockaddr_in local;
	struct tcp_sock *tp;
	struct socket *listener;
	struct socket *client;
	int length;
	int error;

	listener = tcp_retrans_test_socket(test);
	KUNIT_ASSERT_EQ(test, 0,
			kernel_bind(listener,
				    (struct sockaddr_unsized *)&address,
				    sizeof(address)));
	KUNIT_ASSERT_EQ(test, 0, kernel_listen(listener, 8));
	memset(&local, 0, sizeof(local));
	length = kernel_getsockname(listener, (struct sockaddr *)&local);
	KUNIT_ASSERT_EQ(test, sizeof(local), length);
	KUNIT_ASSERT_NE(test, 0, local.sin_port);

	client = tcp_retrans_test_socket(test);
	address.sin_port = local.sin_port;
	tp = tcp_sk(client->sk);
	lock_sock(client->sk);
	tp->repair = 1;
	error = tcp_v4_connect(client->sk,
			       (struct sockaddr_unsized *)&address,
			       sizeof(address));
	tp->snd_wnd = U16_MAX;
	tp->max_window = U16_MAX;
	tp->repair_queue = TCP_SEND_QUEUE;
	tp->repair = 1;
	client->sk->sk_gso_max_size = 65536;
	client->sk->sk_gso_max_segs = 64;
	release_sock(client->sk);
	KUNIT_ASSERT_EQ(test, 0, error);
	client->state = SS_CONNECTED;
	KUNIT_ASSERT_EQ(test, TCP_ESTABLISHED,
			READ_ONCE(client->sk->sk_state));
	return client;
}

static int tcp_retrans_test_queue_locked(struct socket *sock,
					 unsigned int length)
{
	struct msghdr msg = {
		.msg_flags = MSG_MORE,
	};
	struct kvec vector;
	void *data;
	int result;

	if (!length)
		return 0;
	data = kzalloc(length, GFP_KERNEL);
	if (!data)
		return -ENOMEM;
	memset(data, 0x5a, length);
	vector.iov_base = data;
	vector.iov_len = length;
	iov_iter_kvec(&msg.msg_iter, ITER_SOURCE, &vector, 1, length);

	result = tcp_sendmsg_locked(sock->sk, &msg, length);
	if (result == length) {
		__tcp_push_pending_frames(sock->sk, tcp_current_mss(sock->sk),
					  TCP_NAGLE_OFF);
		result = 0;
	}
	kfree(data);
	return result == length ? 0 : result;
}

static struct sk_buff *tcp_retrans_test_head(struct sock *sk)
{
	struct sk_buff *skb = tcp_rtx_queue_head(sk);

	if (skb)
		tcp_sk(sk)->snd_una = TCP_SKB_CB(skb)->seq;
	return skb;
}

static void tcp_retrans_test_single(struct kunit *test)
{
	struct socket *client;
	struct sk_buff *skb;
	struct tcp_sock *tp;
	u32 retrans_stamp;
	int retrans_out;
	u32 total_retrans;
	int error;

	client = tcp_retrans_test_connection(test);
	lock_sock(client->sk);
	KUNIT_ASSERT_EQ(test, 0, tcp_retrans_test_queue_locked(client, 64));
	tp = tcp_sk(client->sk);
	skb = tcp_retrans_test_head(client->sk);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	inet_csk(client->sk)->icsk_mtup.probe_size = 1;
	error = tcp_retransmit_skb(client->sk, skb, 1);
	retrans_out = tp->retrans_out;
	total_retrans = tp->total_retrans;
	retrans_stamp = tp->retrans_stamp;
#ifdef CONFIG_RUST_TCP_RETRANSMIT_PATH
	KUNIT_EXPECT_EQ(test, 0, TCP_SKB_CB(skb)->sacked & TCPCB_RETRANS ?
		       0 : -EINVAL);
	KUNIT_EXPECT_EQ(test, 0, TCP_SKB_CB(skb)->sacked & TCPCB_EVER_RETRANS ?
		       0 : -EINVAL);
#endif
	release_sock(client->sk);
#ifdef CONFIG_RUST_TCP_RETRANSMIT_PATH
	KUNIT_EXPECT_EQ(test, 0, error);
	KUNIT_EXPECT_GT(test, retrans_out, 0);
	KUNIT_EXPECT_GT(test, total_retrans, 0);
	KUNIT_EXPECT_NE(test, retrans_stamp, 0);
#else
	KUNIT_EXPECT_TRUE(test, error == 0 || error == 1);
#endif
}

static void tcp_retrans_test_window(struct kunit *test)
{
	struct socket *client;
	struct sk_buff *skb;
	struct tcp_sock *tp;
	int error;

	client = tcp_retrans_test_connection(test);
	lock_sock(client->sk);
	KUNIT_ASSERT_EQ(test, 0, tcp_retrans_test_queue_locked(client, 128));
	tp = tcp_sk(client->sk);
	skb = tcp_retrans_test_head(client->sk);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	tp->snd_wnd = 0;
	error = tcp_retransmit_skb(client->sk, skb, 1);
	release_sock(client->sk);
#ifdef CONFIG_RUST_TCP_RETRANSMIT_PATH
	KUNIT_EXPECT_EQ(test, 0, error);
#else
	KUNIT_EXPECT_TRUE(test, error == 0 || error == 1);
#endif

	client = tcp_retrans_test_connection(test);
	lock_sock(client->sk);
	KUNIT_ASSERT_EQ(test, 0, tcp_retrans_test_queue_locked(client, 128));
	tp = tcp_sk(client->sk);
	skb = tcp_retrans_test_head(client->sk);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	tp->snd_wnd = 1;
	error = tcp_retransmit_skb(client->sk, skb, 8);
	release_sock(client->sk);
#ifdef CONFIG_RUST_TCP_RETRANSMIT_PATH
	KUNIT_EXPECT_EQ(test, 0, error);
#else
	KUNIT_EXPECT_TRUE(test, error == 0 || error == 1);
#endif
}

static void tcp_retrans_test_queue_paths(struct kunit *test)
{
	struct inet_connection_sock *icsk;
	struct socket *client;
	struct sk_buff *first;
	struct sk_buff *second;
	struct tcp_sock *tp;
	int retrans_out;
	int error;

	client = tcp_retrans_test_connection(test);
	lock_sock(client->sk);
	KUNIT_ASSERT_EQ(test, 0, tcp_retrans_test_queue_locked(client, 16));
	KUNIT_ASSERT_EQ(test, 0, tcp_retrans_test_queue_locked(client, 24));
	tp = tcp_sk(client->sk);
	icsk = inet_csk(client->sk);
	first = tcp_rtx_queue_head(client->sk);
	KUNIT_ASSERT_NOT_NULL(test, first);
	second = skb_rb_next(first);
	KUNIT_ASSERT_NOT_NULL(test, second);
	tp->snd_una = TCP_SKB_CB(first)->seq;
	tp->retransmit_skb_hint = NULL;
	tp->retrans_out = 0;
	tp->lost_out = 1;
	tp->snd_cwnd = tcp_packets_in_flight(tp) + 8;
	icsk->icsk_ca_state = TCP_CA_Recovery;
	TCP_SKB_CB(first)->sacked &= ~TCPCB_LOST;
	TCP_SKB_CB(second)->sacked |= TCPCB_LOST;
	tcp_xmit_retransmit_queue(client->sk);
	retrans_out = tp->retrans_out;
	error = !!(TCP_SKB_CB(second)->sacked & TCPCB_RETRANS) ? 0 : -EINVAL;
	release_sock(client->sk);
#ifdef CONFIG_RUST_TCP_RETRANSMIT_PATH
	KUNIT_EXPECT_EQ(test, 0, error);
	KUNIT_EXPECT_GT(test, retrans_out, 0);
#else
	KUNIT_EXPECT_TRUE(test, error == 0 || error == 1);
#endif
}

static int tcp_retrans_test_worker_connection(struct socket **client)
{
	struct sockaddr_in address = {
		.sin_family = AF_INET,
		.sin_port = htons(65000),
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct tcp_sock *tp;
	int error;

	*client = NULL;
	error = sock_create_kern(&init_net, AF_INET, SOCK_STREAM, IPPROTO_TCP,
				 client);
	if (error)
		return error;
	tp = tcp_sk((*client)->sk);
	lock_sock((*client)->sk);
	tp->repair = 1;
	error = tcp_v4_connect((*client)->sk,
			       (struct sockaddr_unsized *)&address,
			       sizeof(address));
	tp->snd_wnd = U16_MAX;
	tp->max_window = U16_MAX;
	tp->repair_queue = TCP_SEND_QUEUE;
	tp->repair = 1;
	(*client)->sk->sk_gso_max_size = 65536;
	(*client)->sk->sk_gso_max_segs = 64;
	release_sock((*client)->sk);
	if (!error) {
		(*client)->state = SS_CONNECTED;
		return 0;
	}
	if (*client) {
		sock_release(*client);
		*client = NULL;
	}
	return error;
}

static void tcp_retrans_test_worker(struct work_struct *work)
{
	struct tcp_retrans_test_worker *worker =
		container_of(work, struct tcp_retrans_test_worker, work);
	unsigned int index;

	for (index = 0; index < TCP_RETRANS_TEST_CYCLES; index++) {
		struct sk_buff *skb;
		struct socket *client;
		int error;

		error = tcp_retrans_test_worker_connection(&client);
		if (error)
			goto error;
		lock_sock(client->sk);
		error = tcp_retrans_test_queue_locked(client, 32);
		if (error) {
			release_sock(client->sk);
			goto release;
		}
		skb = tcp_retrans_test_head(client->sk);
		error = skb ? tcp_retransmit_skb(client->sk, skb, 1) : -ENOENT;
		release_sock(client->sk);
		sock_release(client);
		if (!error || error == 1)
			continue;
error:
		atomic_inc(&worker->errors);
		continue;
release:
		sock_release(client);
		atomic_inc(&worker->errors);
	}
	complete(&worker->done);
}

static void tcp_retrans_test_concurrent(struct kunit *test)
{
	struct tcp_retrans_test_worker workers[TCP_RETRANS_TEST_WORKERS] = {};
	const unsigned long case_timeout = TCP_RETRANS_TEST_TIMEOUT;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		INIT_WORK(&workers[index].work, tcp_retrans_test_worker);
		KUNIT_ASSERT_TRUE(test, schedule_work(&workers[index].work));
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		unsigned long timeout;

		timeout = wait_for_completion_timeout(&workers[index].done,
						      case_timeout);
		KUNIT_EXPECT_TRUE(test, timeout > 0);
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		cancel_work_sync(&workers[index].work);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
}

#if defined(CONFIG_RUST_TCP_RETRANSMIT_PATH) && \
	defined(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)
static void tcp_retrans_test_cleanup_locked(struct sock *sk);

static void tcp_retrans_test_terminal_boundary(struct kunit *test)
{
	struct sk_buff *skb;
	struct socket *client;
	int error;

	client = tcp_retrans_test_connection(test);
	lock_sock(client->sk);
	KUNIT_ASSERT_EQ(test, 0, tcp_retrans_test_queue_locked(client, 64));
	skb = tcp_retrans_test_head(client->sk);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	rust_tcp_retransmit_test_set_transport(INT_MIN);
	error = tcp_retransmit_skb(client->sk, skb, 1);
	tcp_retrans_test_cleanup_locked(client->sk);
	release_sock(client->sk);
	rust_tcp_retransmit_test_set_transport(0);
	KUNIT_EXPECT_TRUE(test, error == 0 || error == 1);
}

static void tcp_retrans_test_cleanup_locked(struct sock *sk)
{
	tcp_disconnect(sk, 0);
	tcp_write_queue_purge(sk);
	sk_mem_reclaim(sk);
}

static void tcp_retrans_test_expect_clean(struct kunit *test, struct sock *sk,
					  unsigned int stage)
{
	KUNIT_EXPECT_TRUE_MSG(test, skb_queue_empty(&sk->sk_write_queue),
			      "stage=%u write queue", stage);
	KUNIT_EXPECT_EQ_MSG(test, 0, sk->sk_wmem_queued,
			    "stage=%u queued memory", stage);
	KUNIT_EXPECT_EQ_MSG(test, 0, sk->sk_forward_alloc,
			    "stage=%u forward allocation", stage);
}

static struct sk_buff *tcp_retrans_test_second(struct sock *sk)
{
	struct sk_buff *first = tcp_rtx_queue_head(sk);

	return first ? skb_rb_next(first) : NULL;
}

static int tcp_retrans_test_failure_scenario(struct kunit *test,
					     unsigned int stage)
{
	struct inet_connection_sock *icsk;
	struct sk_buff *first;
	struct sk_buff *second;
	struct sk_buff *skb;
	struct tcp_sock *tp;
	struct socket *client;
	int error;

	client = tcp_retrans_test_connection(test);
	lock_sock(client->sk);
	if (stage >= RUST_TCP_RETRANSMIT_QUEUE_ENTRY) {
		KUNIT_ASSERT_EQ(test, 0,
				tcp_retrans_test_queue_locked(client, 16));
		KUNIT_ASSERT_EQ(test, 0,
				tcp_retrans_test_queue_locked(client, 24));
	} else {
		KUNIT_ASSERT_EQ(test, 0,
				tcp_retrans_test_queue_locked(client, 64));
	}

	tp = tcp_sk(client->sk);
	icsk = inet_csk(client->sk);
	first = tcp_retrans_test_head(client->sk);
	if (!first) {
		tcp_retrans_test_cleanup_locked(client->sk);
		tcp_retrans_test_expect_clean(test, client->sk, stage);
		release_sock(client->sk);
		return -ENOENT;
	}
	second = tcp_retrans_test_second(client->sk);
	skb = first;

	if (stage >= RUST_TCP_RETRANSMIT_QUEUE_ENTRY) {
		tp->retransmit_skb_hint = NULL;
		tp->retrans_out = 0;
		tp->lost_out = 1;
		tp->snd_cwnd = tcp_packets_in_flight(tp) + 8;
		icsk->icsk_ca_state = TCP_CA_Recovery;
		TCP_SKB_CB(first)->sacked |= TCPCB_LOST;
		if (stage == RUST_TCP_RETRANSMIT_QUEUE_EMPTY)
			tp->packets_out = 0;
		if (stage == RUST_TCP_RETRANSMIT_QUEUE_HOLE && second) {
			TCP_SKB_CB(first)->sacked &= ~TCPCB_LOST;
			TCP_SKB_CB(second)->sacked |= TCPCB_LOST;
		}
		if (stage == RUST_TCP_RETRANSMIT_QUEUE_HINT)
			tp->retransmit_skb_hint = second ?: first;
		tcp_xmit_retransmit_queue(client->sk);
		tcp_retrans_test_cleanup_locked(client->sk);
		tcp_retrans_test_expect_clean(test, client->sk, stage);
		release_sock(client->sk);
		return 0;
	}

	icsk->icsk_mtup.probe_size = 0;
	switch (stage) {
	case RUST_TCP_RETRANSMIT_PROBE_PENDING:
	case RUST_TCP_RETRANSMIT_PROBE_CLEAR:
		icsk->icsk_mtup.probe_size = 1;
		break;
	case RUST_TCP_RETRANSMIT_HOST_BUSY:
		rust_tcp_retransmit_test_set_host_busy(true);
		break;
	case RUST_TCP_RETRANSMIT_SYN_STRIP:
		TCP_SKB_CB(skb)->seq--;
		TCP_SKB_CB(skb)->tcp_flags |= TCPHDR_SYN;
		break;
	case RUST_TCP_RETRANSMIT_BAD_ACK_WARN:
	case RUST_TCP_RETRANSMIT_BAD_ACK:
		TCP_SKB_CB(skb)->seq--;
		TCP_SKB_CB(skb)->end_seq = TCP_SKB_CB(skb)->seq;
		break;
	case RUST_TCP_RETRANSMIT_TRIM_HEAD:
	case RUST_TCP_RETRANSMIT_TRIM_ERROR:
		TCP_SKB_CB(skb)->seq--;
		break;
	case RUST_TCP_RETRANSMIT_WINDOW_STOP:
		skb = second ?: first;
		tp->snd_wnd = 0;
		break;
	case RUST_TCP_RETRANSMIT_WINDOW_PROBE:
		tp->snd_wnd = 0;
		break;
	case RUST_TCP_RETRANSMIT_WINDOW_CAP:
	case RUST_TCP_RETRANSMIT_WINDOW_ROUND:
	case RUST_TCP_RETRANSMIT_FRAGMENT:
	case RUST_TCP_RETRANSMIT_FRAGMENT_ERROR:
		tp->snd_wnd = 1;
		break;
	case RUST_TCP_RETRANSMIT_COPY_TRANSMIT:
	case RUST_TCP_RETRANSMIT_COPY_SENT:
		rust_tcp_retransmit_test_set_copy(true);
		break;
	default:
		break;
	}

	error = tcp_retransmit_skb(client->sk, skb, 1);
	tcp_retrans_test_cleanup_locked(client->sk);
	tcp_retrans_test_expect_clean(test, client->sk, stage);
	release_sock(client->sk);
	return error == -EAGAIN || error == -EINVAL || error == -EBUSY ? 0 : error;
}

static void tcp_retrans_test_failure_injection(struct kunit *test)
{
	unsigned int stage;

	for (stage = 0; stage < RUST_TCP_RETRANSMIT_STAGE_COUNT; stage++) {
		int error;

		rust_tcp_retransmit_test_reset();
		rust_tcp_retransmit_test_fail_next(stage);
		error = tcp_retrans_test_failure_scenario(test, stage);
		KUNIT_ASSERT_EQ_MSG(test, 0, error, "stage=%u", stage);
		KUNIT_EXPECT_GT_MSG(test, rust_tcp_retransmit_test_count(stage), 0,
				    "stage=%u was not reached", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1,
				    rust_tcp_retransmit_test_failure_count(),
				    "stage=%u", stage);
		rust_tcp_retransmit_test_reset();
	}
}
#endif

static struct kunit_case tcp_retransmit_test_cases[] = {
	KUNIT_CASE(tcp_retrans_test_single),
	KUNIT_CASE(tcp_retrans_test_window),
	KUNIT_CASE(tcp_retrans_test_queue_paths),
	KUNIT_CASE(tcp_retrans_test_concurrent),
#if defined(CONFIG_RUST_TCP_RETRANSMIT_PATH) && \
	defined(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)
	KUNIT_CASE(tcp_retrans_test_terminal_boundary),
	KUNIT_CASE(tcp_retrans_test_failure_injection),
#endif
	{}
};

static int tcp_retrans_test_suite_init(struct kunit *test)
{
	int error;

#if defined(CONFIG_RUST_TCP_RETRANSMIT_PATH) && \
	defined(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)
	rust_tcp_retransmit_test_set_transport(0);
#endif
	rtnl_lock();
	error = dev_open(init_net.loopback_dev, NULL);
	rtnl_unlock();
	return error;
}

static struct kunit_suite tcp_retransmit_test_suite = {
	.name = "tcp_retransmit_path",
	.init = tcp_retrans_test_suite_init,
	.test_cases = tcp_retransmit_test_cases,
};

kunit_test_suite(tcp_retransmit_test_suite);

MODULE_DESCRIPTION("KUnit tests for TCP retransmission transitions");
MODULE_LICENSE("GPL");
