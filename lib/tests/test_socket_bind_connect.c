// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/in.h>
#include <linux/net.h>
#include <linux/netdevice.h>
#include <linux/rtnetlink.h>
#include <linux/socket.h>
#include <linux/socket-bind-connect-rust.h>
#include <linux/workqueue.h>
#include <net/inet_common.h>
#include <net/net_namespace.h>
#include <net/sock.h>
#include <net/tcp.h>

#define BIND_CONNECT_TEST_TIMEOUT (10 * HZ)
#define BIND_CONNECT_TEST_WORKERS 4
#define BIND_CONNECT_TEST_CYCLES 4

struct bind_connect_test_worker {
	struct completion done;
	struct work_struct work;
	atomic_t errors;
};

static void bind_connect_test_release_socket(void *data)
{
	struct socket *sock = data;

	sock_release(sock);
}

static struct socket *bind_connect_test_socket(struct kunit *test, int type,
					       int protocol)
{
	struct socket *sock = NULL;
	int error;

	error = sock_create_kern(&init_net, AF_INET, type, protocol, &sock);
	KUNIT_ASSERT_EQ(test, 0, error);
	KUNIT_ASSERT_NOT_NULL(test, sock);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, bind_connect_test_release_socket,
					 sock));
	return sock;
}

static int bind_connect_test_bind(struct socket *sock,
				  const struct sockaddr_in *address)
{
	return kernel_bind(sock, (struct sockaddr_unsized *)address,
			   sizeof(*address));
}

static int bind_connect_test_connect(struct socket *sock,
				     const struct sockaddr_in *address,
				     int flags)
{
	return kernel_connect(sock, (struct sockaddr_unsized *)address,
			      sizeof(*address), flags);
}

static __be16 bind_connect_test_bound_port(struct kunit *test,
					   struct socket *sock)
{
	struct sockaddr_in address;
	int length;

	memset(&address, 0, sizeof(address));
	length = kernel_getsockname(sock, (struct sockaddr *)&address);
	KUNIT_ASSERT_EQ(test, sizeof(address), length);
	KUNIT_EXPECT_EQ(test, AF_INET, address.sin_family);
	KUNIT_EXPECT_EQ(test, htonl(INADDR_LOOPBACK), address.sin_addr.s_addr);
	return address.sin_port;
}

static struct socket *bind_connect_test_udp_server(struct kunit *test,
						   __be16 *port)
{
	struct sockaddr_in address = {
		.sin_family = AF_INET,
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct socket *server;

	server = bind_connect_test_socket(test, SOCK_DGRAM, 0);
	KUNIT_ASSERT_EQ(test, 0, bind_connect_test_bind(server, &address));
	*port = bind_connect_test_bound_port(test, server);
	KUNIT_EXPECT_NE(test, 0, *port);
	return server;
}

static struct socket *bind_connect_test_connected_udp(struct kunit *test,
						      __be16 *port)
{
	struct sockaddr_in peer = {
		.sin_family = AF_INET,
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct socket *client;

	(void)bind_connect_test_udp_server(test, port);
	peer.sin_port = *port;
	client = bind_connect_test_socket(test, SOCK_DGRAM, 0);
	KUNIT_ASSERT_EQ(test, 0, bind_connect_test_connect(client, &peer, 0));
	return client;
}

struct bind_connect_test_stream_waker {
	struct socket *sock;
	struct work_struct work;
};

static void bind_connect_test_stream_wake(struct work_struct *work)
{
	struct bind_connect_test_stream_waker *waker =
		container_of(work, struct bind_connect_test_stream_waker, work);
	struct sock *sk = waker->sock->sk;

	lock_sock(sk);
	tcp_set_state(sk, TCP_ESTABLISHED);
	sk->sk_state_change(sk);
	release_sock(sk);
}

static int bind_connect_test_stream_transition(struct kunit *test,
					       struct socket *client)
{
	struct bind_connect_test_stream_waker waker;
	int error;

	waker.sock = client;
	INIT_WORK(&waker.work, bind_connect_test_stream_wake);

	lock_sock(client->sk);
	tcp_set_state(client->sk, TCP_SYN_SENT);
	client->state = SS_CONNECTING;
	if (!schedule_work(&waker.work)) {
		release_sock(client->sk);
		KUNIT_FAIL(test, "failed to start stream waker");
		return -EIO;
	}

	error = __inet_stream_connect(client, NULL, 0, 0, 0);
	release_sock(client->sk);
	cancel_work_sync(&waker.work);
	return error;
}

static void bind_connect_test_generic_dispatch(struct kunit *test)
{
	struct sockaddr_in local = {
		.sin_family = AF_INET,
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct sockaddr_in peer = {
		.sin_family = AF_INET,
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct socket *client;
	__be16 port;

	(void)bind_connect_test_udp_server(test, &port);
	peer.sin_port = port;
	client = bind_connect_test_socket(test, SOCK_DGRAM, 0);
	KUNIT_EXPECT_EQ(test, 0,
			__sys_bind_socket(client,
					  (struct sockaddr_storage *)&local,
					  sizeof(local)));

	client = bind_connect_test_socket(test, SOCK_DGRAM, 0);
	KUNIT_EXPECT_EQ(test, 0,
			connect_socket(client, (struct sockaddr_storage *)&peer,
				       sizeof(peer), 0));
}

static void bind_connect_test_bind_validation(struct kunit *test)
{
	struct sockaddr_in address = {
		.sin_family = AF_INET,
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct socket *sock;

	sock = bind_connect_test_socket(test, SOCK_DGRAM, 0);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			inet_bind_sk(sock->sk,
				     (struct sockaddr_unsized *)&address,
				     sizeof(address) - 1));

	address.sin_family = AF_INET6;
	KUNIT_EXPECT_EQ(test, -EAFNOSUPPORT,
			bind_connect_test_bind(sock, &address));

	address.sin_family = AF_UNSPEC;
	address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
	KUNIT_EXPECT_EQ(test, -EAFNOSUPPORT,
			bind_connect_test_bind(sock, &address));

	address.sin_family = AF_INET;
	address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
	KUNIT_EXPECT_EQ(test, 0, bind_connect_test_bind(sock, &address));
	KUNIT_EXPECT_NE(test, 0, bind_connect_test_bound_port(test, sock));
	KUNIT_EXPECT_EQ(test, -EINVAL, bind_connect_test_bind(sock, &address));
}

static void bind_connect_test_datagram_connect(struct kunit *test)
{
	struct sockaddr unspec = {
		.sa_family = AF_UNSPEC,
	};
	struct socket *client;
	__be16 port;

	client = bind_connect_test_connected_udp(test, &port);
	KUNIT_EXPECT_EQ(test, SS_UNCONNECTED, READ_ONCE(client->state));

	KUNIT_EXPECT_EQ(test, 0,
			inet_dgram_connect(client,
					   (struct sockaddr_unsized *)&unspec,
					   sizeof(unspec), 0));
	KUNIT_EXPECT_EQ(test, SS_UNCONNECTED, READ_ONCE(client->state));
}

static void bind_connect_test_stream_connect(struct kunit *test)
{
	struct sockaddr_in peer = {
		.sin_family = AF_INET,
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
		.sin_port = htons(1),
	};
	struct socket *client;

	client = bind_connect_test_socket(test, SOCK_STREAM, IPPROTO_TCP);
	KUNIT_EXPECT_EQ(test, -EINPROGRESS,
			bind_connect_test_connect(client, &peer, O_NONBLOCK));
	KUNIT_EXPECT_EQ(test, SS_CONNECTING, READ_ONCE(client->state));

	KUNIT_EXPECT_EQ(test, 0,
			bind_connect_test_stream_transition(test, client));
	KUNIT_EXPECT_EQ(test, SS_CONNECTED, READ_ONCE(client->state));
}

static void bind_connect_test_stream_close_recovery(struct kunit *test)
{
	struct socket *client;
	int error;

	client = bind_connect_test_socket(test, SOCK_STREAM, IPPROTO_TCP);
	lock_sock(client->sk);
	tcp_set_state(client->sk, TCP_CLOSE);
	client->state = SS_CONNECTING;
	release_sock(client->sk);

	error = inet_stream_connect(client, NULL, 0, 0);
	KUNIT_EXPECT_EQ(test, -ECONNABORTED, error);
	KUNIT_EXPECT_EQ(test, SS_UNCONNECTED, READ_ONCE(client->state));
	KUNIT_EXPECT_EQ(test, 1, client->sk->sk_disconnects);
}

#if defined(CONFIG_RUST_SOCKET_BIND_CONNECT) && \
	defined(CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST)
static int bind_connect_test_run_stage(struct kunit *test, unsigned int stage)
{
	struct sockaddr_in peer = {
		.sin_family = AF_INET,
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct sockaddr unspec = {
		.sa_family = AF_UNSPEC,
	};
	struct socket *client;
	__be16 port;

	if (stage <= RUST_BIND_TEST_GENERIC_BIND_OPS) {
		struct sockaddr_storage *storage =
			(struct sockaddr_storage *)&peer;

		client = bind_connect_test_socket(test, SOCK_DGRAM, 0);
		return __sys_bind_socket(client, storage, sizeof(peer));
	}

	if (stage <= RUST_BIND_TEST_GENERIC_CONNECT_OPS) {
		(void)bind_connect_test_udp_server(test, &port);
		peer.sin_port = port;
		client = bind_connect_test_socket(test, SOCK_DGRAM, 0);
		return connect_socket(client, (struct sockaddr_storage *)&peer,
				      sizeof(peer), 0);
	}

	if (stage <= RUST_BIND_TEST_INET_BIND_UNLOCK) {
		client = bind_connect_test_socket(test, SOCK_DGRAM, 0);
		return bind_connect_test_bind(client, &peer);
	}

	if (stage <= RUST_BIND_TEST_INET_DGRAM_CONNECT) {
		(void)bind_connect_test_udp_server(test, &port);
		peer.sin_port = port;
		client = bind_connect_test_socket(test, SOCK_DGRAM, 0);
		if (stage == RUST_BIND_TEST_INET_DGRAM_DISCONNECT) {
			struct sockaddr_unsized *unsized =
				(struct sockaddr_unsized *)&unspec;

			KUNIT_ASSERT_EQ(test, 0,
					bind_connect_test_connect(client, &peer,
								  0));
			return inet_dgram_connect(client, unsized,
						  sizeof(unspec), 0);
		}
		return bind_connect_test_connect(client, &peer, 0);
	}

	peer.sin_port = htons(1);
	client = bind_connect_test_socket(test, SOCK_STREAM, IPPROTO_TCP);
	if (stage == RUST_BIND_TEST_INET_STREAM_DISCONNECT) {
		return inet_stream_connect(client,
					   (struct sockaddr_unsized *)&unspec,
					   sizeof(unspec), 0);
	}
	if (stage <= RUST_BIND_TEST_INET_STREAM_CONNECT)
		return bind_connect_test_connect(client, &peer, O_NONBLOCK);
	if (stage <= RUST_BIND_TEST_INET_STREAM_ERROR)
		return bind_connect_test_stream_transition(test, client);
	return bind_connect_test_connect(client, &peer, O_NONBLOCK);
}

static void bind_connect_test_failure_injection(struct kunit *test)
{
	unsigned int stage;

	for (stage = 0; stage < RUST_BIND_TEST_STAGE_COUNT; stage++) {
		int error;

		rust_bind_connect_test_reset();
		rust_bind_connect_test_fail_next(stage);
		error = bind_connect_test_run_stage(test, stage);
		KUNIT_EXPECT_EQ_MSG(test, -EIO, error, "stage=%u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1,
				    rust_bind_connect_test_count(stage),
				    "stage=%u", stage);
		KUNIT_EXPECT_EQ(test, 1,
				rust_bind_connect_test_failure_count());
	}
}
#endif

static void bind_connect_test_worker(struct work_struct *work)
{
	struct bind_connect_test_worker *worker =
		container_of(work, struct bind_connect_test_worker, work);
	unsigned int index;

	for (index = 0; index < BIND_CONNECT_TEST_CYCLES; index++) {
		struct sockaddr_in server_address = {
			.sin_family = AF_INET,
			.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
		};
		struct sockaddr_in peer = {
			.sin_family = AF_INET,
			.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
		};
		struct sockaddr_in local;
		struct socket *client = NULL;
		struct socket *server = NULL;
		int length;
		int ret;

		ret = sock_create_kern(&init_net, AF_INET, SOCK_DGRAM, 0,
				       &server);
		if (ret)
			goto error;
		ret = kernel_bind(server,
				  (struct sockaddr_unsized *)&server_address,
				  sizeof(server_address));
		if (ret)
			goto error;
		memset(&local, 0, sizeof(local));
		length = kernel_getsockname(server, (struct sockaddr *)&local);
		if (length != sizeof(local) || !local.sin_port)
			goto error;

		ret = sock_create_kern(&init_net, AF_INET, SOCK_DGRAM, 0,
				       &client);
		if (ret)
			goto error;
		peer.sin_port = local.sin_port;
		ret = kernel_connect(client, (struct sockaddr_unsized *)&peer,
				     sizeof(peer), 0);
		if (ret)
			goto error;

		sock_release(client);
		sock_release(server);
		continue;
error:
		if (client)
			sock_release(client);
		if (server)
			sock_release(server);
		atomic_inc(&worker->errors);
	}

	complete(&worker->done);
}

static void bind_connect_test_concurrent(struct kunit *test)
{
	struct bind_connect_test_worker workers[BIND_CONNECT_TEST_WORKERS] = {};
	const unsigned long case_timeout = BIND_CONNECT_TEST_TIMEOUT;
	unsigned int index;
	unsigned long timeout;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		INIT_WORK(&workers[index].work, bind_connect_test_worker);
		KUNIT_ASSERT_TRUE(test, schedule_work(&workers[index].work));
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		struct completion *done = &workers[index].done;

		timeout = wait_for_completion_timeout(done, case_timeout);
		KUNIT_EXPECT_TRUE(test, timeout > 0);
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++)
		cancel_work_sync(&workers[index].work);
	for (index = 0; index < ARRAY_SIZE(workers); index++)
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
}

static struct kunit_case bind_connect_test_cases[] = {
	KUNIT_CASE(bind_connect_test_generic_dispatch),
	KUNIT_CASE(bind_connect_test_bind_validation),
	KUNIT_CASE(bind_connect_test_datagram_connect),
	KUNIT_CASE(bind_connect_test_stream_connect),
	KUNIT_CASE(bind_connect_test_stream_close_recovery),
#if defined(CONFIG_RUST_SOCKET_BIND_CONNECT) && \
	defined(CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST)
	KUNIT_CASE(bind_connect_test_failure_injection),
#endif
	KUNIT_CASE(bind_connect_test_concurrent),
	{}
};

static int bind_connect_test_suite_init(struct kunit *test)
{
	int error;

	rtnl_lock();
	error = dev_open(init_net.loopback_dev, NULL);
	rtnl_unlock();
	return error;
}

static struct kunit_suite bind_connect_test_suite = {
	.name = "socket_bind_connect",
	.init = bind_connect_test_suite_init,
	.test_cases = bind_connect_test_cases,
};

kunit_test_suite(bind_connect_test_suite);

MODULE_DESCRIPTION("KUnit tests for socket bind and connect state");
MODULE_LICENSE("GPL");
