// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/in.h>
#include <linux/net.h>
#include <linux/netdevice.h>
#include <linux/rtnetlink.h>
#include <linux/skbuff.h>
#include <linux/socket.h>
#include <linux/tcp-write-queue-state-rust.h>
#include <linux/workqueue.h>
#include <net/inet_common.h>
#include <net/net_namespace.h>
#include <net/sock.h>
#include <net/tcp.h>

#define TCP_WRITE_QUEUE_TEST_TIMEOUT (20 * HZ)
#define TCP_WRITE_QUEUE_TEST_WORKERS 4
#define TCP_WRITE_QUEUE_TEST_CYCLES 3

struct tcp_write_queue_test_worker {
	struct completion done;
	struct work_struct work;
	atomic_t errors;
};

static void tcp_write_queue_test_clear_pressure(void *data)
{
	WRITE_ONCE(tcp_memory_pressure, 0);
}

static void tcp_write_queue_test_release_socket(void *data)
{
	struct socket *sock = data;

	sock_release(sock);
}

static struct socket *tcp_write_queue_test_socket(struct kunit *test)
{
	struct socket *sock = NULL;
	int error;

	error = sock_create_kern(&init_net, AF_INET, SOCK_STREAM, IPPROTO_TCP,
				 &sock);
	KUNIT_ASSERT_EQ(test, 0, error);
	KUNIT_ASSERT_NOT_NULL(test, sock);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test,
					 tcp_write_queue_test_release_socket,
					 sock));
	return sock;
}

static struct sk_buff *tcp_write_queue_test_skb(struct socket *sock)
{
	return tcp_stream_alloc_skb(sock->sk, GFP_KERNEL, false);
}

#ifdef CONFIG_RUST_TCP_WRITE_QUEUE_STATE
static void tcp_write_queue_test_release_unqueued_skb(struct sk_buff *skb)
{
	/*
	 * tcp_stream_alloc_skb() initializes tcp_tsorted_anchor, which shares
	 * storage with destructor and _skb_refdst.  Clear that storage before
	 * releasing an skb that the test did not publish to a TCP queue.
	 */
	tcp_skb_tsorted_anchor_cleanup(skb);
	kfree_skb(skb);
}
#endif

static struct sk_buff *tcp_write_queue_test_append(struct kunit *test,
						   struct socket *sock)
{
	struct sk_buff *skb;

	skb = tcp_write_queue_test_skb(sock);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	lock_sock(sock->sk);
	tcp_skb_entail(sock->sk, skb);
	release_sock(sock->sk);
	return skb;
}

static void tcp_write_queue_test_pressure(struct kunit *test)
{
	struct socket *sock;
	unsigned long first;

	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test,
					 tcp_write_queue_test_clear_pressure,
					 NULL));
	WRITE_ONCE(tcp_memory_pressure, 0);
	sock = tcp_write_queue_test_socket(test);
	tcp_enter_memory_pressure(sock->sk);
	first = READ_ONCE(tcp_memory_pressure);
	KUNIT_EXPECT_NE(test, 0, first);
	tcp_enter_memory_pressure(sock->sk);
	KUNIT_EXPECT_EQ(test, first, READ_ONCE(tcp_memory_pressure));
	tcp_leave_memory_pressure(sock->sk);
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(tcp_memory_pressure));
}

static void tcp_write_queue_test_stream_memory(struct kunit *test)
{
	struct tcp_sock *tp;
	struct socket *sock;

	sock = tcp_write_queue_test_socket(test);
	tp = tcp_sk(sock->sk);
	WRITE_ONCE(tp->write_seq, 100);
	WRITE_ONCE(tp->snd_nxt, 80);
	WRITE_ONCE(tp->notsent_lowat, 100);
	KUNIT_EXPECT_TRUE(test, tcp_stream_memory_free(sock->sk, 0));
	KUNIT_EXPECT_TRUE(test, tcp_stream_memory_free(sock->sk, 1));
	WRITE_ONCE(tp->snd_nxt, 0);
	KUNIT_EXPECT_FALSE(test, tcp_stream_memory_free(sock->sk, 0));
	KUNIT_EXPECT_FALSE(test, tcp_stream_memory_free(sock->sk, 1));
}

static void tcp_write_queue_test_wmem_schedule(struct kunit *test)
{
	struct socket *sock;
	int copy;

	sock = tcp_write_queue_test_socket(test);
	lock_sock(sock->sk);
	copy = tcp_wmem_schedule(sock->sk, 256);
	KUNIT_EXPECT_GT(test, copy, 0);
	KUNIT_EXPECT_LE(test, copy, 256);
	release_sock(sock->sk);
}

static void tcp_write_queue_test_push_mark(struct kunit *test)
{
	struct tcp_sock *tp;
	struct sk_buff *skb;
	struct socket *sock;

	sock = tcp_write_queue_test_socket(test);
	skb = tcp_write_queue_test_append(test, sock);
	tp = tcp_sk(sock->sk);
	WRITE_ONCE(tp->pushed_seq, 0);
	WRITE_ONCE(tp->write_seq, 4096);
	lock_sock(sock->sk);
	tcp_mark_push(tp, skb);
	KUNIT_EXPECT_TRUE(test, TCP_SKB_CB(skb)->tcp_flags & TCPHDR_PSH);
	KUNIT_EXPECT_EQ(test, 4096, READ_ONCE(tp->pushed_seq));
	release_sock(sock->sk);
}

static void tcp_write_queue_test_entail(struct kunit *test)
{
	struct tcp_sock *tp;
	struct sk_buff *skb;
	struct socket *sock;

	sock = tcp_write_queue_test_socket(test);
	tp = tcp_sk(sock->sk);
	WRITE_ONCE(tp->write_seq, 2048);
	tp->nonagle = TCP_NAGLE_PUSH;
	skb = tcp_write_queue_test_skb(sock);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	lock_sock(sock->sk);
	tcp_skb_entail(sock->sk, skb);
	KUNIT_EXPECT_PTR_EQ(test, skb, tcp_write_queue_tail(sock->sk));
	KUNIT_EXPECT_EQ(test, 2048, TCP_SKB_CB(skb)->seq);
	KUNIT_EXPECT_EQ(test, 2048, TCP_SKB_CB(skb)->end_seq);
	KUNIT_EXPECT_EQ(test, TCPHDR_ACK, TCP_SKB_CB(skb)->tcp_flags);
	KUNIT_EXPECT_FALSE(test, tp->nonagle & TCP_NAGLE_PUSH);
	KUNIT_EXPECT_GT(test, READ_ONCE(sock->sk->sk_wmem_queued), 0);
	tcp_write_queue_purge(sock->sk);
	release_sock(sock->sk);
}

static void tcp_write_queue_test_purge(struct kunit *test)
{
	struct inet_connection_sock *icsk;
	struct tcp_sock *tp;
	struct socket *sock;

	sock = tcp_write_queue_test_socket(test);
	tp = tcp_sk(sock->sk);
	icsk = inet_csk(sock->sk);
	tcp_write_queue_test_append(test, sock);
	tcp_write_queue_test_append(test, sock);
	lock_sock(sock->sk);
	tp->packets_out = 3;
	icsk->icsk_backoff = 2;
	tcp_write_queue_purge(sock->sk);
	KUNIT_EXPECT_NULL(test, tcp_send_head(sock->sk));
	KUNIT_EXPECT_TRUE(test, tcp_rtx_queue_empty(sock->sk));
	KUNIT_EXPECT_EQ(test, 0, tp->packets_out);
	KUNIT_EXPECT_EQ(test, 0, icsk->icsk_backoff);
	release_sock(sock->sk);
}

static int tcp_write_queue_test_worker_cycle(void)
{
	struct socket *sock;
	struct sk_buff *skb;
	int error;

	error = sock_create_kern(&init_net, AF_INET, SOCK_STREAM, IPPROTO_TCP,
				 &sock);
	if (error)
		return error;
	skb = tcp_stream_alloc_skb(sock->sk, GFP_KERNEL, false);
	if (!skb) {
		sock_release(sock);
		return -ENOMEM;
	}
	lock_sock(sock->sk);
	tcp_skb_entail(sock->sk, skb);
	tcp_write_queue_purge(sock->sk);
	release_sock(sock->sk);
	sock_release(sock);
	return 0;
}

static void tcp_write_queue_test_worker(struct work_struct *work)
{
	struct tcp_write_queue_test_worker *worker =
		container_of(work, struct tcp_write_queue_test_worker, work);
	unsigned int index;

	for (index = 0; index < TCP_WRITE_QUEUE_TEST_CYCLES; index++) {
		if (tcp_write_queue_test_worker_cycle())
			atomic_inc(&worker->errors);
	}
	complete(&worker->done);
}

static void tcp_write_queue_test_concurrent(struct kunit *test)
{
	struct tcp_write_queue_test_worker
		workers[TCP_WRITE_QUEUE_TEST_WORKERS] = {};
	const unsigned long case_timeout = TCP_WRITE_QUEUE_TEST_TIMEOUT;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		INIT_WORK(&workers[index].work, tcp_write_queue_test_worker);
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

#if defined(CONFIG_RUST_TCP_WRITE_QUEUE_STATE) && \
	defined(CONFIG_TCP_WRITE_QUEUE_STATE_KUNIT_TEST)
static void tcp_write_queue_test_failure_injection(struct kunit *test)
{
	static const unsigned int stages[] = {
		RUST_TCP_WRITE_QUEUE_STAGE_PRESSURE_READ,
		RUST_TCP_WRITE_QUEUE_STAGE_STREAM_SEQ,
		RUST_TCP_WRITE_QUEUE_STAGE_WMEM_TRY,
		RUST_TCP_WRITE_QUEUE_STAGE_PUSH_FLAGS,
		RUST_TCP_WRITE_QUEUE_STAGE_ENTAIL_ENTRY,
		RUST_TCP_WRITE_QUEUE_STAGE_PURGE_ENTRY,
	};
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(stages); index++) {
		struct socket *sock;
		struct sk_buff *skb;
		unsigned int stage = stages[index];

		sock = tcp_write_queue_test_socket(test);
		rust_tcp_write_queue_test_reset();
		rust_tcp_write_queue_test_fail_next(stage);
		switch (stage) {
		case RUST_TCP_WRITE_QUEUE_STAGE_PRESSURE_READ:
			tcp_enter_memory_pressure(sock->sk);
			break;
		case RUST_TCP_WRITE_QUEUE_STAGE_STREAM_SEQ:
			tcp_stream_memory_free(sock->sk, 0);
			break;
		case RUST_TCP_WRITE_QUEUE_STAGE_WMEM_TRY:
			tcp_wmem_schedule(sock->sk, 128);
			break;
		case RUST_TCP_WRITE_QUEUE_STAGE_PUSH_FLAGS:
			skb = tcp_write_queue_test_skb(sock);
			KUNIT_ASSERT_NOT_NULL(test, skb);
			tcp_mark_push(tcp_sk(sock->sk), skb);
			tcp_write_queue_test_release_unqueued_skb(skb);
			break;
		case RUST_TCP_WRITE_QUEUE_STAGE_ENTAIL_ENTRY:
			skb = tcp_write_queue_test_skb(sock);
			KUNIT_ASSERT_NOT_NULL(test, skb);
			tcp_skb_entail(sock->sk, skb);
			tcp_write_queue_test_release_unqueued_skb(skb);
			break;
		case RUST_TCP_WRITE_QUEUE_STAGE_PURGE_ENTRY:
			tcp_write_queue_purge(sock->sk);
			break;
		}
		KUNIT_EXPECT_GT_MSG(test,
				    rust_tcp_write_queue_test_count(stage), 0,
				    "stage=%u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1,
				    rust_tcp_write_queue_test_failure_count(),
				    "stage=%u", stage);
		rust_tcp_write_queue_test_reset();
	}
}
#endif

static struct kunit_case tcp_write_queue_test_cases[] = {
	KUNIT_CASE(tcp_write_queue_test_pressure),
	KUNIT_CASE(tcp_write_queue_test_stream_memory),
	KUNIT_CASE(tcp_write_queue_test_wmem_schedule),
	KUNIT_CASE(tcp_write_queue_test_push_mark),
	KUNIT_CASE(tcp_write_queue_test_entail),
	KUNIT_CASE(tcp_write_queue_test_purge),
	KUNIT_CASE(tcp_write_queue_test_concurrent),
#if defined(CONFIG_RUST_TCP_WRITE_QUEUE_STATE) && \
	defined(CONFIG_TCP_WRITE_QUEUE_STATE_KUNIT_TEST)
	KUNIT_CASE(tcp_write_queue_test_failure_injection),
#endif
	{}
};

static struct kunit_suite tcp_write_queue_test_suite = {
	.name = "tcp_write_queue_state",
	.test_cases = tcp_write_queue_test_cases,
};

kunit_test_suite(tcp_write_queue_test_suite);

MODULE_DESCRIPTION("KUnit tests for TCP write-queue and memory state");
MODULE_LICENSE("GPL");
