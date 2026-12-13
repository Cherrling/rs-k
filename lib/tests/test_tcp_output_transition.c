// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/in.h>
#include <linux/net.h>
#include <linux/netdevice.h>
#include <linux/rtnetlink.h>
#include <linux/skbuff.h>
#include <linux/socket.h>
#include <linux/tcp-output-transition-rust.h>
#include <linux/workqueue.h>
#include <net/inet_common.h>
#include <net/net_namespace.h>
#include <net/sock.h>
#include <net/tcp.h>

#define TCP_OUTPUT_TEST_TIMEOUT (20 * HZ)
#define TCP_OUTPUT_TEST_WORKERS 4
#define TCP_OUTPUT_TEST_CYCLES 4

struct tcp_output_test_worker {
	struct completion done;
	struct work_struct work;
	atomic_t errors;
};

static void tcp_output_test_release_socket(void *data)
{
	struct socket *sock = data;

	sock_release(sock);
}

static struct socket *tcp_output_test_socket(struct kunit *test)
{
	struct socket *sock = NULL;
	int error;

	error = sock_create_kern(&init_net, AF_INET, SOCK_STREAM, IPPROTO_TCP,
				 &sock);
	KUNIT_ASSERT_EQ(test, 0, error);
	KUNIT_ASSERT_NOT_NULL(test, sock);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, tcp_output_test_release_socket,
					 sock));
	return sock;
}

static struct socket *tcp_output_test_connection_mode(struct kunit *test,
						      bool repair)
{
	struct sockaddr_in address = {
		.sin_family = AF_INET,
		.sin_port = htons(65000),
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct tcp_sock *tp;
	struct socket *client;
	int error;

	client = tcp_output_test_socket(test);
	tp = tcp_sk(client->sk);
	lock_sock(client->sk);
	tp->repair = 1;
	error = tcp_v4_connect(client->sk,
			       (struct sockaddr_unsized *)&address,
			       sizeof(address));
	tp->snd_wnd = U16_MAX;
	tp->max_window = U16_MAX;
	tp->repair = repair;
	client->sk->sk_gso_max_size = 65536;
	client->sk->sk_gso_max_segs = 64;
	if (repair)
		tp->repair_queue = TCP_SEND_QUEUE;
	release_sock(client->sk);
	KUNIT_ASSERT_EQ(test, 0, error);
	client->state = SS_CONNECTED;
	KUNIT_ASSERT_EQ(test, TCP_ESTABLISHED,
			READ_ONCE(client->sk->sk_state));
	return client;
}

static struct socket *tcp_output_test_connection(struct kunit *test)
{
	return tcp_output_test_connection_mode(test, false);
}

static int tcp_output_test_send(struct socket *sock, const void *data,
				size_t length, int flags)
{
	struct msghdr msg = {
		.msg_flags = flags,
	};
	struct kvec vector = {
		.iov_base = (void *)data,
		.iov_len = length,
	};

	return kernel_sendmsg(sock, &msg, &vector, 1, length);
}

static int tcp_output_test_send_locked(struct socket *sock, unsigned int length)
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

	lock_sock(sock->sk);
	result = tcp_sendmsg_locked(sock->sk, &msg, length);
	release_sock(sock->sk);
	kfree(data);
	return result == length ? 0 : result;
}

#ifdef CONFIG_RUST_TCP_OUTPUT_TRANSITION
static int tcp_output_test_queue(struct socket *sock, unsigned int length)
{
	struct tcp_sock *tp;
	struct sk_buff *skb;
	int error = 0;

	lock_sock(sock->sk);
	tp = tcp_sk(sock->sk);
	if (length) {
		skb = alloc_skb_fclone(MAX_TCP_HEADER + length, GFP_KERNEL);
		if (skb) {
			skb_reserve(skb, MAX_TCP_HEADER);
			skb_put_zero(skb, length);
			skb->ip_summed = CHECKSUM_PARTIAL;
			INIT_LIST_HEAD(&skb->tcp_tsorted_anchor);
		}
	} else {
		skb = tcp_stream_alloc_skb(sock->sk, GFP_KERNEL, false);
	}
	if (!skb) {
		error = -ENOMEM;
		goto out;
	}
	TCP_SKB_CB(skb)->seq = tp->write_seq;
	TCP_SKB_CB(skb)->end_seq = tp->write_seq + length;
	TCP_SKB_CB(skb)->tcp_flags = TCPHDR_ACK;
	tcp_queue_skb(sock->sk, skb);
out:
	release_sock(sock->sk);
	return error;
}

static int tcp_output_test_remove_empty(struct socket *sock)
{
	lock_sock(sock->sk);
	tcp_remove_empty_skb(sock->sk);
	release_sock(sock->sk);
	return 0;
}
#endif

static int tcp_output_test_push(struct socket *sock, int flags,
				unsigned int queued)
{
	struct tcp_sock *tp;
	int size_goal = 0;
	int mss_now;
	int error;

	error = tcp_output_test_send_locked(sock, queued);
	if (error)
		return error;
	lock_sock(sock->sk);
	tp = tcp_sk(sock->sk);
	mss_now = tcp_send_mss(sock->sk, &size_goal, flags);
	tcp_push(sock->sk, flags, mss_now, tp->nonagle, size_goal);
	release_sock(sock->sk);
	return mss_now > 0 ? 0 : -EINVAL;
}

static int tcp_output_test_pending(struct socket *sock)
{
	unsigned int mss_now;

	lock_sock(sock->sk);
	mss_now = tcp_current_mss(sock->sk);
	__tcp_push_pending_frames(sock->sk, mss_now, TCP_NAGLE_OFF);
	release_sock(sock->sk);
	return 0;
}

#ifdef CONFIG_RUST_TCP_OUTPUT_TRANSITION
static int tcp_output_test_push_one(struct socket *sock, unsigned int mss_now)
{
	lock_sock(sock->sk);
	tcp_push_one(sock->sk, mss_now);
	release_sock(sock->sk);
	return 0;
}
#endif

static void tcp_output_test_mss(struct kunit *test)
{
	struct socket *client;
	int size_goal = 0;
	int mss_now;

	client = tcp_output_test_connection(test);
	lock_sock(client->sk);
	mss_now = tcp_send_mss(client->sk, &size_goal, 0);
	KUNIT_EXPECT_GT(test, mss_now, 0);
	KUNIT_EXPECT_GE(test, size_goal, mss_now);
	mss_now = tcp_send_mss(client->sk, &size_goal, MSG_OOB);
	KUNIT_EXPECT_EQ(test, size_goal, mss_now);
	release_sock(client->sk);
}

#ifdef CONFIG_RUST_TCP_OUTPUT_TRANSITION
static void tcp_output_test_empty_queue(struct kunit *test)
{
	struct socket *client;
	u32 write_seq;

	client = tcp_output_test_connection(test);
	lock_sock(client->sk);
	write_seq = tcp_sk(client->sk)->write_seq;
	release_sock(client->sk);
	KUNIT_ASSERT_EQ(test, 0, tcp_output_test_queue(client, 0));
	KUNIT_EXPECT_EQ(test, 0, tcp_output_test_remove_empty(client));
	lock_sock(client->sk);
	KUNIT_EXPECT_TRUE(test, tcp_write_queue_empty(client->sk));
	KUNIT_EXPECT_EQ(test, write_seq, tcp_sk(client->sk)->write_seq);
	release_sock(client->sk);
}
#endif

static void tcp_output_test_push_paths(struct kunit *test)
{
	static const char first[] = "push";
	static const char second[] = "pending";
	struct socket *client;
#ifdef CONFIG_RUST_TCP_OUTPUT_TRANSITION
	struct socket *push_client;
	struct tcp_sock *tp;
	u32 push_snd_nxt;
	int mss_now;
	int size_goal = 0;
#endif
	u32 write_seq;

	client = tcp_output_test_connection_mode(test, true);
	write_seq = tcp_sk(client->sk)->write_seq;
	KUNIT_ASSERT_EQ(test, sizeof(first) - 1,
			tcp_output_test_send(client, first, sizeof(first) - 1,
					     MSG_MORE));
	KUNIT_ASSERT_EQ(test, 0, tcp_output_test_push(client, 0, 0));
	KUNIT_EXPECT_GT(test, tcp_sk(client->sk)->write_seq, write_seq);

	KUNIT_ASSERT_EQ(test, sizeof(second) - 1,
			tcp_output_test_send(client, second, sizeof(second) - 1,
					     MSG_MORE));
	KUNIT_ASSERT_EQ(test, 0, tcp_output_test_pending(client));

#ifdef CONFIG_RUST_TCP_OUTPUT_TRANSITION
	push_client = tcp_output_test_connection(test);
	lock_sock(push_client->sk);
	mss_now = tcp_send_mss(push_client->sk, &size_goal, 0);
	tp = tcp_sk(push_client->sk);
	push_snd_nxt = tp->snd_nxt;
	release_sock(push_client->sk);
	KUNIT_ASSERT_GT(test, mss_now, 0);
	KUNIT_ASSERT_EQ(test, 0, tcp_output_test_queue(push_client, mss_now));
	KUNIT_ASSERT_EQ(test, 0, tcp_output_test_push_one(push_client, mss_now));
	lock_sock(push_client->sk);
	tp = tcp_sk(push_client->sk);
	KUNIT_EXPECT_GT(test, tp->snd_nxt, push_snd_nxt);
	release_sock(push_client->sk);
#endif
}

static void tcp_output_test_stalled(struct kunit *test)
{
	struct socket *client;

	client = tcp_output_test_connection(test);
	lock_sock(client->sk);
	__tcp_push_pending_frames(client->sk, tcp_current_mss(client->sk),
				  TCP_NAGLE_OFF);
	release_sock(client->sk);
}

static int tcp_output_test_worker_connection(struct socket **client)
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
		goto out;
	tp = tcp_sk((*client)->sk);
	lock_sock((*client)->sk);
	tp->repair = 1;
	error = tcp_v4_connect((*client)->sk,
			       (struct sockaddr_unsized *)&address,
			       sizeof(address));
	tp->snd_wnd = U16_MAX;
	tp->max_window = U16_MAX;
	(*client)->sk->sk_gso_max_size = 65536;
	(*client)->sk->sk_gso_max_segs = 64;
	tp->repair_queue = TCP_SEND_QUEUE;
	tp->repair = 1;
	release_sock((*client)->sk);
	if (error)
		goto out;
	(*client)->state = SS_CONNECTED;
out:
	if (error) {
		if (*client)
			sock_release(*client);
		*client = NULL;
	}
	return error;
}

static void tcp_output_test_worker(struct work_struct *work)
{
	struct tcp_output_test_worker *worker =
		container_of(work, struct tcp_output_test_worker, work);
	unsigned int index;

	for (index = 0; index < TCP_OUTPUT_TEST_CYCLES; index++) {
		char data[] = "concurrent";
		struct socket *client;
		int error;

		error = tcp_output_test_worker_connection(&client);
		if (error)
			goto error;
		error = tcp_output_test_send(client, data, sizeof(data), 0);
		if (error != sizeof(data))
			goto release;
		sock_release(client);
		continue;
release:
		sock_release(client);
error:
		atomic_inc(&worker->errors);
	}
	complete(&worker->done);
}

static void tcp_output_test_concurrent(struct kunit *test)
{
	struct tcp_output_test_worker workers[TCP_OUTPUT_TEST_WORKERS] = {};
	const unsigned long case_timeout = TCP_OUTPUT_TEST_TIMEOUT;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		INIT_WORK(&workers[index].work, tcp_output_test_worker);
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

#if defined(CONFIG_RUST_TCP_OUTPUT_TRANSITION) && \
	defined(CONFIG_TCP_OUTPUT_TRANSITION_KUNIT_TEST)
static int tcp_output_test_failure_path(struct socket *client,
					unsigned int stage)
{
	int size_goal = 0;
	int mss_now;

	if (stage <= RUST_TCP_OUTPUT_SEND_MSS_SIZE_GOAL) {
		lock_sock(client->sk);
		mss_now = tcp_send_mss(client->sk, &size_goal, 0);
		release_sock(client->sk);
		return mss_now > 0 ? 0 : -EINVAL;
	}

	if (stage <= RUST_TCP_OUTPUT_QUEUE_WMEM_CHARGE)
		return tcp_output_test_queue(client, 0);

	if (stage <= RUST_TCP_OUTPUT_REMOVE_FREE) {
		int error;

		error = tcp_output_test_queue(client, 0);
		if (error)
			return error;
		return tcp_output_test_remove_empty(client);
	}

	if (stage <= RUST_TCP_OUTPUT_PUSH_DISPATCH)
		return tcp_output_test_push(client, 0, 1);

	if (stage <= RUST_TCP_OUTPUT_PENDING_PROBE) {
		int error;

		error = tcp_output_test_send_locked(client, 8);
		if (error)
			return error;
		return tcp_output_test_pending(client);
	}

	if (stage <= RUST_TCP_OUTPUT_PUSH_ONE_WRITE) {
		int error;

		lock_sock(client->sk);
		mss_now = tcp_send_mss(client->sk, &size_goal, 0);
		release_sock(client->sk);
		if (mss_now <= 0)
			return -EINVAL;
		error = tcp_output_test_queue(client, mss_now);
		if (error)
			return error;
		return tcp_output_test_push_one(client, mss_now);
	}

	if (stage == RUST_TCP_OUTPUT_XMIT_RETURN_STALLED)
		return tcp_output_test_pending(client);

	if (stage == RUST_TCP_OUTPUT_XMIT_RETURN_SENT ||
	    (stage >= RUST_TCP_OUTPUT_XMIT_NEW_DATA &&
	     stage <= RUST_TCP_OUTPUT_XMIT_SENT)) {
		struct tcp_sock *tp = tcp_sk(client->sk);
		int error;

		lock_sock(client->sk);
		tp->repair = 1;
		tp->repair_queue = TCP_SEND_QUEUE;
		release_sock(client->sk);
		error = tcp_output_test_send_locked(client, 8);
		if (error)
			return error;
		return tcp_output_test_pending(client);
	}

	{
		int error;

		error = tcp_output_test_send_locked(client, 8);
		if (error)
			return error;
		return tcp_output_test_pending(client);
	}
}

static void tcp_output_test_failure_injection(struct kunit *test)
{
	unsigned int stage;

	for (stage = 0; stage < RUST_TCP_OUTPUT_STAGE_COUNT; stage++) {
		struct socket *client;
		int error;

		client = tcp_output_test_connection(test);
		rust_tcp_output_test_reset();
		rust_tcp_output_test_fail_next(stage);
		error = tcp_output_test_failure_path(client, stage);
		KUNIT_ASSERT_EQ_MSG(test, 0, error, "stage=%u", stage);
		KUNIT_EXPECT_GT_MSG(test, rust_tcp_output_test_count(stage), 0,
				    "stage=%u was not reached", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1,
				    rust_tcp_output_test_failure_count(),
				    "stage=%u", stage);
		rust_tcp_output_test_reset();
	}
}
#endif

static struct kunit_case tcp_output_test_cases[] = {
	KUNIT_CASE(tcp_output_test_mss),
#ifdef CONFIG_RUST_TCP_OUTPUT_TRANSITION
	KUNIT_CASE(tcp_output_test_empty_queue),
#endif
	KUNIT_CASE(tcp_output_test_push_paths),
	KUNIT_CASE(tcp_output_test_stalled),
	KUNIT_CASE(tcp_output_test_concurrent),
#if defined(CONFIG_RUST_TCP_OUTPUT_TRANSITION) && \
	defined(CONFIG_TCP_OUTPUT_TRANSITION_KUNIT_TEST)
	KUNIT_CASE(tcp_output_test_failure_injection),
#endif
	{}
};

static int tcp_output_test_suite_init(struct kunit *test)
{
	int error;

	rtnl_lock();
	error = dev_open(init_net.loopback_dev, NULL);
	rtnl_unlock();
	return error;
}

static struct kunit_suite tcp_output_test_suite = {
	.name = "tcp_output_transition",
	.init = tcp_output_test_suite_init,
	.test_cases = tcp_output_test_cases,
};

kunit_test_suite(tcp_output_test_suite);

MODULE_DESCRIPTION("KUnit tests for TCP output transitions");
MODULE_LICENSE("GPL");
