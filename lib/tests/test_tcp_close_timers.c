// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/in.h>
#include <linux/net.h>
#include <linux/netdevice.h>
#include <linux/rtnetlink.h>
#include <linux/skbuff.h>
#include <linux/socket.h>
#include <linux/tcp-close-timers-rust.h>
#include <linux/workqueue.h>
#include <net/inet_common.h>
#include <net/net_namespace.h>
#include <net/sock.h>
#include <net/tcp.h>

#define TCP_CLOSE_TEST_TIMEOUT (20 * HZ)
#define TCP_CLOSE_TEST_WORKERS 4
#define TCP_CLOSE_TEST_CYCLES 4

struct tcp_close_test_worker {
	struct completion done;
	struct work_struct work;
	atomic_t errors;
};

static void tcp_close_test_release_socket(void *data)
{
	struct socket *sock = data;

	sock_release(sock);
}

static struct socket *tcp_close_test_socket(struct kunit *test)
{
	struct socket *sock = NULL;
	int error;

	error = sock_create_kern(&init_net, AF_INET, SOCK_STREAM, IPPROTO_TCP,
				 &sock);
	KUNIT_ASSERT_EQ(test, 0, error);
	KUNIT_ASSERT_NOT_NULL(test, sock);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, tcp_close_test_release_socket,
					 sock));
	return sock;
}

static struct socket *tcp_close_test_connection(struct kunit *test)
{
	struct sockaddr_in address = {
		.sin_family = AF_INET,
		.sin_port = htons(65000),
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct tcp_sock *tp;
	struct socket *client;
	int error;

	client = tcp_close_test_socket(test);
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
	return client;
}

static int tcp_close_test_queue_locked(struct socket *sock,
				       unsigned int length)
{
	struct msghdr msg = {
		.msg_flags = MSG_MORE,
	};
	struct kvec vector;
	void *data;
	int result;

	data = kzalloc(length, GFP_KERNEL);
	if (!data)
		return -ENOMEM;
	memset(data, 0x5a, length);
	vector.iov_base = data;
	vector.iov_len = length;
	iov_iter_kvec(&msg.msg_iter, ITER_SOURCE, &vector, 1, length);
	result = tcp_sendmsg_locked(sock->sk, &msg, length);
	kfree(data);
	return result == length ? 0 : result;
}

static void tcp_close_test_fin_append(struct kunit *test)
{
	struct tcp_sock *tp;
	struct socket *client;
	u32 write_seq;

	client = tcp_close_test_connection(test);
	lock_sock(client->sk);
	KUNIT_ASSERT_EQ(test, 0, tcp_close_test_queue_locked(client, 64));
	tp = tcp_sk(client->sk);
	write_seq = tp->write_seq;
	tcp_send_fin(client->sk);
	sock_set_flag(client->sk, SOCK_LINGER);
	WRITE_ONCE(client->sk->sk_lingertime, 0);
	release_sock(client->sk);
	KUNIT_EXPECT_EQ(test, write_seq + 1, tp->write_seq);
}

static void tcp_close_test_zero_linger(struct kunit *test)
{
	struct socket *client;

	client = tcp_close_test_connection(test);
	lock_sock(client->sk);
	sock_set_flag(client->sk, SOCK_LINGER);
	WRITE_ONCE(client->sk->sk_lingertime, 0);
	release_sock(client->sk);
	kunit_remove_action(test, tcp_close_test_release_socket, client);
	sock_release(client);
	KUNIT_SUCCEED(test);
}

static void tcp_close_test_normal_close(struct kunit *test)
{
	struct socket *client;

	client = tcp_close_test_connection(test);
	kunit_remove_action(test, tcp_close_test_release_socket, client);
	sock_release(client);
	KUNIT_SUCCEED(test);
}

#ifdef CONFIG_RUST_TCP_CLOSE_TIMERS
static void tcp_close_test_timer_policy(struct kunit *test)
{
	struct inet_connection_sock *icsk;
	struct socket *client;
	int retries;

	client = tcp_close_test_connection(test);
	lock_sock(client->sk);
	icsk = inet_csk(client->sk);
	WRITE_ONCE(icsk->icsk_probes_out, 3);
	icsk->icsk_probes_tstamp = jiffies;
	tcp_probe_timer(client->sk);
	KUNIT_EXPECT_EQ(test, 0, icsk->icsk_probes_out);
	KUNIT_EXPECT_EQ(test, 0, icsk->icsk_probes_tstamp);

	icsk->icsk_retransmits = 0;
	KUNIT_EXPECT_EQ(test, 0, tcp_write_timeout(client->sk));
	retries = tcp_orphan_retries(client->sk, true);
	KUNIT_EXPECT_EQ(test, 8, retries);
	tcp_keepalive_state(client->sk);
	sock_set_flag(client->sk, SOCK_LINGER);
	WRITE_ONCE(client->sk->sk_lingertime, 0);
	release_sock(client->sk);
	kunit_remove_action(test, tcp_close_test_release_socket, client);
	sock_release(client);
	KUNIT_SUCCEED(test);
}

#ifdef CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST
struct tcp_close_test_transition {
	int state;
	int next;
	int fin;
};

static void tcp_close_test_transition_table(struct kunit *test)
{
	const struct tcp_close_test_transition cases[] = {
		{ 0, TCP_CLOSE, 0 },
		{ TCP_ESTABLISHED, TCP_FIN_WAIT1, 1 },
		{ TCP_SYN_SENT, TCP_CLOSE, 0 },
		{ TCP_SYN_RECV, TCP_FIN_WAIT1, 1 },
		{ TCP_FIN_WAIT1, TCP_FIN_WAIT1, 0 },
		{ TCP_FIN_WAIT2, TCP_FIN_WAIT2, 0 },
		{ TCP_TIME_WAIT, TCP_CLOSE, 0 },
		{ TCP_CLOSE, TCP_CLOSE, 0 },
		{ TCP_CLOSE_WAIT, TCP_LAST_ACK, 1 },
		{ TCP_LAST_ACK, TCP_LAST_ACK, 0 },
		{ TCP_LISTEN, TCP_CLOSE, 0 },
		{ TCP_CLOSING, TCP_CLOSING, 0 },
		{ TCP_NEW_SYN_RECV, TCP_CLOSE, 0 },
	};
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(cases); index++) {
		int action;

		action = rust_tcp_close_timers_test_transition(cases[index].state);

		KUNIT_EXPECT_EQ_MSG(test, cases[index].next,
				    action & TCP_STATE_MASK,
				    "state=%d", cases[index].state);
		KUNIT_EXPECT_EQ_MSG(test, cases[index].fin,
				    !!(action & TCP_ACTION_FIN),
				    "state=%d", cases[index].state);
	}
}

static void tcp_close_test_fin_memory_pressure(struct kunit *test)
{
	struct sock *sk;
	struct socket *client;
	u32 snd_nxt;

	client = tcp_close_test_connection(test);
	sk = client->sk;
	lock_sock(sk);
	KUNIT_ASSERT_EQ(test, 0, tcp_close_test_queue_locked(client, 64));
	__tcp_push_pending_frames(sk, tcp_current_mss(sk), TCP_NAGLE_OFF);
	snd_nxt = tcp_sk(sk)->snd_nxt;
	rust_tcp_close_timers_test_set_fin_memory_pressure(true);
	tcp_send_fin(sk);
	rust_tcp_close_timers_test_set_fin_memory_pressure(false);
	sock_set_flag(sk, SOCK_LINGER);
	WRITE_ONCE(sk->sk_lingertime, 0);
	release_sock(sk);
	KUNIT_EXPECT_EQ(test, snd_nxt + 1, tcp_sk(sk)->snd_nxt);
}

static void tcp_close_test_failure_injection(struct kunit *test)
{
	unsigned int stage;

	for (stage = 0; stage < RUST_TCP_CLOSE_TIMERS_STAGE_COUNT; stage++) {
		rust_tcp_close_timers_test_reset();
		rust_tcp_close_timers_test_fail_next(stage);
		rust_tcp_close_timers_test_observe_all();
		KUNIT_EXPECT_GT_MSG(test, rust_tcp_close_timers_test_count(stage),
				    0, "stage=%u was not reached", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1,
				    rust_tcp_close_timers_test_failure_count(),
				    "stage=%u", stage);
	}
	rust_tcp_close_timers_test_reset();
}
#endif
#endif

static void tcp_close_test_worker(struct work_struct *work)
{
	struct tcp_close_test_worker *worker =
		container_of(work, struct tcp_close_test_worker, work);
	unsigned int cycle;

	for (cycle = 0; cycle < TCP_CLOSE_TEST_CYCLES; cycle++) {
		struct sockaddr_in address = {
			.sin_family = AF_INET,
			.sin_port = htons(65000),
			.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
		};
		struct tcp_sock *tp;
		struct socket *client;
		int error;

		error = sock_create_kern(&init_net, AF_INET, SOCK_STREAM,
					 IPPROTO_TCP, &client);
		if (error)
			goto error;
		tp = tcp_sk(client->sk);
		lock_sock(client->sk);
		tp->repair = 1;
		error = tcp_v4_connect(client->sk,
				       (struct sockaddr_unsized *)&address,
				       sizeof(address));
		tp->repair = 1;
		sock_set_flag(client->sk, SOCK_LINGER);
		WRITE_ONCE(client->sk->sk_lingertime, 0);
		release_sock(client->sk);
		if (error) {
			sock_release(client);
			goto error;
		}
		client->state = SS_CONNECTED;
		sock_release(client);
	}
	complete(&worker->done);
	return;

error:
	atomic_inc(&worker->errors);
	complete(&worker->done);
}

static void tcp_close_test_concurrent(struct kunit *test)
{
	struct tcp_close_test_worker workers[TCP_CLOSE_TEST_WORKERS] = {};
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		INIT_WORK(&workers[index].work, tcp_close_test_worker);
		KUNIT_ASSERT_TRUE(test, schedule_work(&workers[index].work));
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		unsigned long timeout;

		timeout = wait_for_completion_timeout(&workers[index].done,
						      TCP_CLOSE_TEST_TIMEOUT);
		KUNIT_EXPECT_TRUE(test, timeout > 0);
		cancel_work_sync(&workers[index].work);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
}

static struct kunit_case tcp_close_test_cases[] = {
	KUNIT_CASE(tcp_close_test_fin_append),
	KUNIT_CASE(tcp_close_test_zero_linger),
	KUNIT_CASE(tcp_close_test_normal_close),
	KUNIT_CASE(tcp_close_test_concurrent),
#ifdef CONFIG_RUST_TCP_CLOSE_TIMERS
	KUNIT_CASE(tcp_close_test_timer_policy),
#ifdef CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST
	KUNIT_CASE(tcp_close_test_transition_table),
	KUNIT_CASE(tcp_close_test_fin_memory_pressure),
	KUNIT_CASE(tcp_close_test_failure_injection),
#endif
#endif
	{}
};

static int tcp_close_test_suite_init(struct kunit *test)
{
	int error;

	rtnl_lock();
	error = dev_open(init_net.loopback_dev, NULL);
	rtnl_unlock();
	return error;
}

static struct kunit_suite tcp_close_test_suite = {
	.name = "tcp_close_timers",
	.init = tcp_close_test_suite_init,
	.test_cases = tcp_close_test_cases,
};

kunit_test_suite(tcp_close_test_suite);

MODULE_DESCRIPTION("KUnit tests for TCP close and timer policy");
MODULE_LICENSE("GPL");
