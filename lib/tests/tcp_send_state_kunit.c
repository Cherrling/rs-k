// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/in.h>
#include <linux/net.h>
#include <linux/netdevice.h>
#include <linux/rtnetlink.h>
#include <linux/skbuff.h>
#include <linux/socket.h>
#include <linux/tcp-send-state-rust.h>
#include <linux/workqueue.h>
#include <net/inet_common.h>
#include <net/net_namespace.h>
#include <net/sock.h>
#include <net/tcp.h>

#define TCP_SEND_TEST_TIMEOUT (20 * HZ)
#define TCP_SEND_TEST_WORKERS 4
#define TCP_SEND_TEST_CYCLES 3

struct tcp_send_test_worker {
	struct completion done;
	struct work_struct work;
	atomic_t errors;
};

static void tcp_send_test_release_socket(void *data)
{
	struct socket *sock = data;

	sock_release(sock);
}

static struct socket *tcp_send_test_socket(struct kunit *test)
{
	struct socket *sock = NULL;
	int error;

	error = sock_create_kern(&init_net, AF_INET, SOCK_STREAM, IPPROTO_TCP,
				 &sock);
	KUNIT_ASSERT_EQ(test, 0, error);
	KUNIT_ASSERT_NOT_NULL(test, sock);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, tcp_send_test_release_socket,
					 sock));
	return sock;
}

static struct socket *tcp_send_test_connection_mode(struct kunit *test,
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

	client = tcp_send_test_socket(test);
	tp = tcp_sk(client->sk);
	lock_sock(client->sk);
	tp->repair = 1;
	error = tcp_v4_connect(client->sk, (struct sockaddr_unsized *)&address,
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
	KUNIT_ASSERT_EQ(test, TCP_ESTABLISHED, READ_ONCE(client->sk->sk_state));
	return client;
}

static struct socket *tcp_send_test_connection(struct kunit *test)
{
	return tcp_send_test_connection_mode(test, true);
}

static int tcp_send_test_send(struct socket *sock, const void *data,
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

static int tcp_send_test_send_locked(struct socket *sock, const void *data,
				     size_t length, int flags)
{
	struct msghdr msg = {
		.msg_flags = flags,
	};
	struct kvec vector = {
		.iov_base = (void *)data,
		.iov_len = length,
	};
	int result;

	iov_iter_kvec(&msg.msg_iter, ITER_SOURCE, &vector, 1, length);
	lock_sock(sock->sk);
	result = tcp_sendmsg_locked(sock->sk, &msg, length);
	release_sock(sock->sk);
	return result;
}

static void tcp_send_test_basic(struct kunit *test)
{
	static const char data[] = "send-state";
	struct tcp_sock *tp;
	struct socket *client;
	u32 write_seq;

	client = tcp_send_test_connection(test);
	tp = tcp_sk(client->sk);
	write_seq = READ_ONCE(tp->write_seq);
	KUNIT_ASSERT_EQ(test, sizeof(data) - 1,
			tcp_send_test_send(client, data, sizeof(data) - 1,
					   MSG_MORE));
	KUNIT_EXPECT_GT(test, READ_ONCE(tp->write_seq), write_seq);
}

static void tcp_send_test_more_eor(struct kunit *test)
{
	static const char first[] = "abc";
	static const char second[] = "de";
	struct tcp_sock *tp;
	struct socket *client;
	u32 write_seq;

	client = tcp_send_test_connection(test);
	tp = tcp_sk(client->sk);
	write_seq = READ_ONCE(tp->write_seq);
	KUNIT_ASSERT_EQ(test, sizeof(first) - 1,
			tcp_send_test_send(client, first, sizeof(first) - 1,
					   MSG_MORE));
	KUNIT_ASSERT_EQ(test, sizeof(second) - 1,
			tcp_send_test_send(client, second, sizeof(second) - 1,
					   MSG_EOR));
	KUNIT_EXPECT_EQ(test, sizeof(first) + sizeof(second) - 2,
			READ_ONCE(tp->write_seq) - write_seq);
}

static void tcp_send_test_locked_splice(struct kunit *test)
{
	static const char data[] = "splice-eof";
	struct socket *client;

	client = tcp_send_test_connection(test);
	KUNIT_ASSERT_EQ(test, sizeof(data) - 1,
			tcp_send_test_send_locked(client, data,
						  sizeof(data) - 1, MSG_MORE));
	tcp_splice_eof(client);
	KUNIT_EXPECT_EQ(test, TCP_ESTABLISHED, READ_ONCE(client->sk->sk_state));
}

static void tcp_send_test_zerocopy_reject(struct kunit *test)
{
	static const char data[] = "zerocopy-send";
	struct socket *client;

	client = tcp_send_test_connection(test);
	sock_set_flag(client->sk, SOCK_ZEROCOPY);
	client->sk->sk_route_caps |= NETIF_F_SG;
	KUNIT_EXPECT_EQ(test, -EFAULT,
			tcp_send_test_send_locked(client, data,
						  sizeof(data) - 1,
						  MSG_ZEROCOPY | MSG_MORE));
}

static void tcp_send_test_splice_pages(struct kunit *test)
{
	static const char data[] = "splice-pages";
	struct socket *client;

	client = tcp_send_test_connection(test);
	client->sk->sk_route_caps |= NETIF_F_SG;
	KUNIT_ASSERT_EQ(test, sizeof(data) - 1,
			tcp_send_test_send_locked(client, data,
						  sizeof(data) - 1,
						  MSG_SPLICE_PAGES | MSG_MORE));
}

static void tcp_send_test_rate_limited(struct kunit *test)
{
	struct tcp_sock *tp;
	struct socket *client;

	client = tcp_send_test_connection(test);
	tp = tcp_sk(client->sk);
	lock_sock(client->sk);
	tp->write_seq = tp->snd_nxt;
	tp->mss_cache = 1460;
	tp->lost_out = 0;
	tp->retrans_out = 0;
	tp->app_limited = 0;
	tcp_rate_check_app_limited(client->sk);
	KUNIT_EXPECT_NE(test, 0, tp->app_limited);
	release_sock(client->sk);
}

static void tcp_send_test_fastopen_reject(struct kunit *test)
{
	struct sockaddr_in address = {
		.sin_family = AF_INET,
		.sin_port = htons(65000),
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct msghdr msg = {
		.msg_name = &address,
		.msg_namelen = sizeof(address),
		.msg_flags = MSG_FASTOPEN,
	};
	struct socket *client;
	int saved_fastopen;
	int copied = 0;

	client = tcp_send_test_connection(test);
	saved_fastopen =
		READ_ONCE(sock_net(client->sk)->ipv4.sysctl_tcp_fastopen);
	WRITE_ONCE(sock_net(client->sk)->ipv4.sysctl_tcp_fastopen, 0);
	lock_sock(client->sk);
	KUNIT_EXPECT_EQ(test, -EOPNOTSUPP,
			tcp_sendmsg_fastopen(client->sk, &msg, &copied, 0,
					     NULL));
	release_sock(client->sk);
	WRITE_ONCE(sock_net(client->sk)->ipv4.sysctl_tcp_fastopen,
		   saved_fastopen);
}

static void tcp_send_test_shutdown_error(struct kunit *test)
{
	static const char data[] = "shutdown";
	struct socket *client;

	client = tcp_send_test_connection(test);
	lock_sock(client->sk);
	client->sk->sk_shutdown |= SEND_SHUTDOWN;
	KUNIT_EXPECT_EQ(test, -EPIPE,
			tcp_sendmsg_locked(client->sk,
					   &(struct msghdr){
						   .msg_flags = 0,
					   },
					   sizeof(data) - 1));
	release_sock(client->sk);
}

static int tcp_send_test_worker_connection(struct socket **client)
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
	tp->repair_queue = TCP_SEND_QUEUE;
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

static void tcp_send_test_worker(struct work_struct *work)
{
	struct tcp_send_test_worker *worker =
		container_of(work, struct tcp_send_test_worker, work);
	unsigned int index;

	for (index = 0; index < TCP_SEND_TEST_CYCLES; index++) {
		char data[] = "concurrent-send";
		struct socket *client;
		int error;

		error = tcp_send_test_worker_connection(&client);
		if (error)
			goto error;
		error = tcp_send_test_send(client, data, sizeof(data), 0);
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

static void tcp_send_test_concurrent(struct kunit *test)
{
	struct tcp_send_test_worker workers[TCP_SEND_TEST_WORKERS] = {};
	const unsigned long case_timeout = TCP_SEND_TEST_TIMEOUT;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		INIT_WORK(&workers[index].work, tcp_send_test_worker);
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

#if defined(CONFIG_RUST_TCP_SEND_STATE) && \
	defined(CONFIG_TCP_SEND_STATE_KUNIT_TEST)
static void tcp_send_test_failure_injection(struct kunit *test)
{
	static const unsigned int stages[] = {
		RUST_TCP_SEND_STAGE_ENTRY,     RUST_TCP_SEND_STAGE_LOCKED_ENTRY,
		RUST_TCP_SEND_STAGE_COPY_PATH, RUST_TCP_SEND_STAGE_COPY_DATA,
		RUST_TCP_SEND_STAGE_COMMIT,    RUST_TCP_SEND_STAGE_TIMESTAMP,
		RUST_TCP_SEND_STAGE_OUT_PUSH,
	};
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(stages); index++) {
		static const char data[] = "failure";
		struct socket *client;
		unsigned int stage = stages[index];
		int error;

		client = tcp_send_test_connection(test);
		rust_tcp_send_test_reset();
		rust_tcp_send_test_fail_next(stage);
		error = tcp_send_test_send(client, data, sizeof(data), 0);
		if (stage == RUST_TCP_SEND_STAGE_ENTRY ||
		    stage == RUST_TCP_SEND_STAGE_LOCKED_ENTRY)
			KUNIT_EXPECT_EQ_MSG(test, -EIO, error, "stage=%u",
					    stage);
		else
			KUNIT_EXPECT_EQ_MSG(test, sizeof(data), error,
					    "stage=%u", stage);
		KUNIT_EXPECT_GT_MSG(test, rust_tcp_send_test_count(stage), 0,
				    "stage=%u was not reached", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1, rust_tcp_send_test_failure_count(),
				    "stage=%u", stage);
		rust_tcp_send_test_reset();
	}
}
#endif

static struct kunit_case tcp_send_test_cases[] = {
	KUNIT_CASE(tcp_send_test_basic),
	KUNIT_CASE(tcp_send_test_more_eor),
	KUNIT_CASE(tcp_send_test_locked_splice),
	KUNIT_CASE(tcp_send_test_zerocopy_reject),
	KUNIT_CASE(tcp_send_test_splice_pages),
	KUNIT_CASE(tcp_send_test_rate_limited),
	KUNIT_CASE(tcp_send_test_fastopen_reject),
	KUNIT_CASE(tcp_send_test_shutdown_error),
	KUNIT_CASE(tcp_send_test_concurrent),
#if defined(CONFIG_RUST_TCP_SEND_STATE) && \
	defined(CONFIG_TCP_SEND_STATE_KUNIT_TEST)
	KUNIT_CASE(tcp_send_test_failure_injection),
#endif
	{}
};

static int tcp_send_test_suite_init(struct kunit *test)
{
	int error;

	rtnl_lock();
	error = dev_open(init_net.loopback_dev, NULL);
	rtnl_unlock();
	return error;
}

static struct kunit_suite tcp_send_test_suite = {
	.name = "tcp_send_state",
	.init = tcp_send_test_suite_init,
	.test_cases = tcp_send_test_cases,
};

kunit_test_suite(tcp_send_test_suite);

MODULE_DESCRIPTION("KUnit tests for TCP send admission and queue state");
MODULE_LICENSE("GPL");
