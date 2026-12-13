// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/in.h>
#include <linux/jiffies.h>
#include <linux/net.h>
#include <linux/net_tstamp.h>
#include <linux/socket-option-state-rust.h>
#include <linux/socket.h>
#include <linux/sock_diag.h>
#include <linux/string.h>
#include <linux/workqueue.h>
#include <net/net_namespace.h>
#include <net/sock.h>
#include <net/tcp.h>

#define SOCKET_OPTION_TEST_WORKERS 4
#define SOCKET_OPTION_TEST_LOOPS 64
#define SOCKET_OPTION_TEST_TIMEOUT (20 * HZ)

struct socket_option_test_worker {
	struct completion done;
	struct work_struct work;
	atomic_t errors;
};

static void socket_option_test_release(void *data)
{
	struct socket *sock = data;

	sock_release(sock);
}

static struct socket *socket_option_test_socket_domain(struct kunit *test,
						       int domain, int type,
						       int protocol)
{
	struct socket *sock = NULL;
	int error;

	error = sock_create_kern(&init_net, domain, type, protocol, &sock);
	KUNIT_ASSERT_EQ(test, 0, error);
	KUNIT_ASSERT_NOT_NULL(test, sock);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, socket_option_test_release,
					 sock));
	return sock;
}

static struct socket *socket_option_test_socket_type(struct kunit *test,
						     int type, int protocol)
{
	return socket_option_test_socket_domain(test, AF_INET, type, protocol);
}

static struct socket *socket_option_test_socket(struct kunit *test)
{
	return socket_option_test_socket_type(test, SOCK_DGRAM, IPPROTO_UDP);
}

static int socket_option_set(struct socket *sock, int option, int value)
{
	return sk_setsockopt(sock->sk, SOL_SOCKET, option,
			     KERNEL_SOCKPTR(&value), sizeof(value));
}

static int socket_option_get(struct socket *sock, int option, int *value)
{
	int len = sizeof(*value);

	return sk_getsockopt(sock->sk, SOL_SOCKET, option,
			     KERNEL_SOCKPTR(value), KERNEL_SOCKPTR(&len));
}

static void socket_option_test_basic_flags(struct kunit *test)
{
	struct socket *sock = socket_option_test_socket(test);
	int value;

	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_DONTROUTE, 1));
	KUNIT_EXPECT_EQ(test, 0, socket_option_get(sock, SO_DONTROUTE, &value));
	KUNIT_EXPECT_EQ(test, 1, value);

	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_BROADCAST, 1));
	KUNIT_EXPECT_EQ(test, 0, socket_option_get(sock, SO_BROADCAST, &value));
	KUNIT_EXPECT_EQ(test, 1, value);

	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_RCVMARK, 1));
	KUNIT_EXPECT_EQ(test, 0, socket_option_get(sock, SO_RCVMARK, &value));
	KUNIT_EXPECT_EQ(test, 1, value);

	KUNIT_EXPECT_EQ(test, 0,
			socket_option_set(sock, SO_SELECT_ERR_QUEUE, 1));
	KUNIT_EXPECT_EQ(test, 0,
			socket_option_get(sock, SO_SELECT_ERR_QUEUE, &value));
	KUNIT_EXPECT_EQ(test, 1, value);
}

static void socket_option_test_buffers(struct kunit *test)
{
	struct socket *sock = socket_option_test_socket(test);
	int ret, value;

	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_SNDBUF, 8192));
	KUNIT_EXPECT_EQ(test, 0, socket_option_get(sock, SO_SNDBUF, &value));
	KUNIT_EXPECT_GE(test, value, 8192);
	KUNIT_EXPECT_TRUE(test, sock->sk->sk_userlocks & SOCK_SNDBUF_LOCK);

	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_RCVBUF, 8192));
	KUNIT_EXPECT_EQ(test, 0, socket_option_get(sock, SO_RCVBUF, &value));
	KUNIT_EXPECT_GE(test, value, 8192);
	KUNIT_EXPECT_TRUE(test, sock->sk->sk_userlocks & SOCK_RCVBUF_LOCK);

	KUNIT_EXPECT_EQ(test, -EINVAL,
			socket_option_set(sock, SO_RESERVE_MEM, -1));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			socket_option_set(sock, SO_RESERVE_MEM, SZ_1G + 1));
	ret = socket_option_set(sock, SO_RESERVE_MEM, 0);
	KUNIT_EXPECT_TRUE(test, ret == 0 || ret == -EOPNOTSUPP);
}

static void socket_option_test_identity(struct kunit *test)
{
	struct socket *sock = socket_option_test_socket(test);
	int value;

	KUNIT_EXPECT_EQ(test, 0, socket_option_get(sock, SO_TYPE, &value));
	KUNIT_EXPECT_EQ(test, SOCK_DGRAM, value);
	KUNIT_EXPECT_EQ(test, 0, socket_option_get(sock, SO_DOMAIN, &value));
	KUNIT_EXPECT_EQ(test, AF_INET, value);
	KUNIT_EXPECT_EQ(test, 0, socket_option_get(sock, SO_PROTOCOL, &value));
	KUNIT_EXPECT_EQ(test, IPPROTO_UDP, value);

	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_PRIORITY, 2));
	KUNIT_EXPECT_EQ(test, 0, socket_option_get(sock, SO_PRIORITY, &value));
	KUNIT_EXPECT_EQ(test, 2, value);
}

static void socket_option_test_timeout(struct kunit *test)
{
	struct __kernel_sock_timeval timeout = {
		.tv_sec = 1,
		.tv_usec = 500000,
	};
	struct __kernel_sock_timeval result = {};
	struct socket *sock = socket_option_test_socket(test);
	int len = sizeof(result);
	int error;

	error = sk_setsockopt(sock->sk, SOL_SOCKET, SO_SNDTIMEO_NEW,
			      KERNEL_SOCKPTR(&timeout), sizeof(timeout));
	KUNIT_EXPECT_EQ(test, 0, error);
	error = sk_getsockopt(sock->sk, SOL_SOCKET, SO_SNDTIMEO_NEW,
			      KERNEL_SOCKPTR(&result), KERNEL_SOCKPTR(&len));
	KUNIT_EXPECT_EQ(test, 0, error);
	KUNIT_EXPECT_EQ(test, 1, result.tv_sec);
	KUNIT_EXPECT_EQ(test, 500000, result.tv_usec);
}

static void socket_option_test_timeout_errors(struct kunit *test)
{
	struct __kernel_sock_timeval invalid = {
		.tv_sec = 1,
		.tv_usec = USEC_PER_SEC,
	};
	struct __kernel_sock_timeval negative = {
		.tv_sec = -1,
		.tv_usec = 0,
	};
	struct socket *sock = socket_option_test_socket(test);

	KUNIT_EXPECT_EQ(test, -EDOM,
			sk_setsockopt(sock->sk, SOL_SOCKET, SO_SNDTIMEO_NEW,
				      KERNEL_SOCKPTR(&invalid),
				      sizeof(invalid)));
	KUNIT_EXPECT_EQ(test, 0,
			sk_setsockopt(sock->sk, SOL_SOCKET, SO_SNDTIMEO_NEW,
				      KERNEL_SOCKPTR(&negative),
				      sizeof(negative)));
	KUNIT_EXPECT_EQ(test, 0, sock->sk->sk_sndtimeo);
}

static void socket_option_test_lengths(struct kunit *test)
{
	struct socket *sock = socket_option_test_socket(test);
	int value = 1;
	int len = 0;
	int error;

	error = sk_setsockopt(sock->sk, SOL_SOCKET, SO_DONTROUTE,
			      KERNEL_SOCKPTR(&value), 0);
	KUNIT_EXPECT_EQ(test, -EINVAL, error);
	error = sk_getsockopt(sock->sk, SOL_SOCKET, 0x7fff,
			      KERNEL_SOCKPTR(&value), KERNEL_SOCKPTR(&len));
	KUNIT_EXPECT_EQ(test, -ENOPROTOOPT, error);
}

static void socket_option_test_bind_index(struct kunit *test)
{
	struct socket *sock = socket_option_test_socket(test);
	int value;

	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_BINDTOIFINDEX, 1));
	KUNIT_EXPECT_EQ(test, 0,
			socket_option_get(sock, SO_BINDTOIFINDEX, &value));
	KUNIT_EXPECT_EQ(test, 1, value);
}

static void socket_option_test_bind_device(struct kunit *test)
{
	char loopback[] = "lo";
	char name[IFNAMSIZ] = {};
	struct socket *sock = socket_option_test_socket(test);
	int len = sizeof(name);

	KUNIT_EXPECT_EQ(test, 0,
			sk_setsockopt(sock->sk, SOL_SOCKET, SO_BINDTODEVICE,
				      KERNEL_SOCKPTR(loopback),
				      sizeof(loopback)));
	KUNIT_EXPECT_EQ(test, 0,
			sk_getsockopt(sock->sk, SOL_SOCKET, SO_BINDTODEVICE,
				      KERNEL_SOCKPTR(name),
				      KERNEL_SOCKPTR(&len)));
	KUNIT_EXPECT_EQ(test, sizeof(loopback), len);
	KUNIT_EXPECT_STREQ(test, loopback, name);

	KUNIT_EXPECT_EQ(test, 0,
			sk_setsockopt(sock->sk, SOL_SOCKET, SO_BINDTODEVICE,
				      KERNEL_SOCKPTR(loopback), 0));
	len = sizeof(name);
	KUNIT_EXPECT_EQ(test, 0,
			sk_getsockopt(sock->sk, SOL_SOCKET, SO_BINDTODEVICE,
				      KERNEL_SOCKPTR(name),
				      KERNEL_SOCKPTR(&len)));
	KUNIT_EXPECT_EQ(test, 0, len);
}

static void socket_option_test_ancillary(struct kunit *test)
{
	struct socket *sock = socket_option_test_socket(test);

	KUNIT_EXPECT_EQ(test, -EOPNOTSUPP,
			socket_option_set(sock, SO_PASSCRED, 1));
	KUNIT_EXPECT_EQ(test, -EOPNOTSUPP,
			socket_option_set(sock, SO_PASSPIDFD, 1));
	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_ZEROCOPY, 1));
}

static void socket_option_test_unix_ancillary(struct kunit *test)
{
	struct socket *sock =
		socket_option_test_socket_domain(test, AF_UNIX, SOCK_DGRAM, 0);
	int value;

	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_PASSCRED, 1));
	KUNIT_EXPECT_EQ(test, 0, socket_option_get(sock, SO_PASSCRED, &value));
	KUNIT_EXPECT_EQ(test, 1, value);

	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_PASSPIDFD, 1));
	KUNIT_EXPECT_EQ(test, 0, socket_option_get(sock, SO_PASSPIDFD, &value));
	KUNIT_EXPECT_EQ(test, 1, value);

	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_PASSRIGHTS, 1));
	KUNIT_EXPECT_EQ(test, 0,
			socket_option_get(sock, SO_PASSRIGHTS, &value));
	KUNIT_EXPECT_EQ(test, 1, value);

	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_PEEK_OFF, 7));
	KUNIT_EXPECT_EQ(test, 0, socket_option_get(sock, SO_PEEK_OFF, &value));
	KUNIT_EXPECT_EQ(test, 7, value);
}

static void socket_option_test_timestamping(struct kunit *test)
{
	struct so_timestamping timestamping = {
		.flags = SOF_TIMESTAMPING_RX_SOFTWARE,
	};
	struct so_timestamping result = {};
	struct socket *sock = socket_option_test_socket(test);
	int error, len = sizeof(result);
	int value;

	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_TIMESTAMP_OLD, 1));
	KUNIT_EXPECT_EQ(test, 0,
			socket_option_get(sock, SO_TIMESTAMP_OLD, &value));
	KUNIT_EXPECT_EQ(test, 1, value);

	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_TIMESTAMP_NEW, 1));
	KUNIT_EXPECT_EQ(test, 0,
			socket_option_get(sock, SO_TIMESTAMP_OLD, &value));
	KUNIT_EXPECT_EQ(test, 0, value);
	KUNIT_EXPECT_EQ(test, 0,
			socket_option_get(sock, SO_TIMESTAMP_NEW, &value));
	KUNIT_EXPECT_EQ(test, 1, value);

	KUNIT_EXPECT_EQ(test, 0,
			sk_setsockopt(sock->sk, SOL_SOCKET, SO_TIMESTAMPING_NEW,
				      KERNEL_SOCKPTR(&timestamping),
				      sizeof(timestamping)));
	KUNIT_EXPECT_EQ(test, 0,
			sk_getsockopt(sock->sk, SOL_SOCKET, SO_TIMESTAMPING_NEW,
				      KERNEL_SOCKPTR(&result),
				      KERNEL_SOCKPTR(&len)));
	KUNIT_EXPECT_EQ(test, SOF_TIMESTAMPING_RX_SOFTWARE, result.flags);
	KUNIT_EXPECT_EQ(test, sizeof(result), len);

	timestamping.flags = 0;
	KUNIT_EXPECT_EQ(test, 0,
			sk_setsockopt(sock->sk, SOL_SOCKET, SO_TIMESTAMPING_NEW,
				      KERNEL_SOCKPTR(&timestamping),
				      sizeof(timestamping)));
	len = sizeof(result);
	KUNIT_EXPECT_EQ(test, 0,
			sk_getsockopt(sock->sk, SOL_SOCKET, SO_TIMESTAMPING_NEW,
				      KERNEL_SOCKPTR(&result),
				      KERNEL_SOCKPTR(&len)));
	KUNIT_EXPECT_EQ(test, 0, result.flags);

	{
		struct so_timestamping ident = {
			.flags = SOF_TIMESTAMPING_OPT_ID,
		};
		struct socket *tcp;
		struct tcp_sock *tp;

		tcp = socket_option_test_socket_type(test, SOCK_STREAM,
						     IPPROTO_TCP);
		tp = tcp_sk(tcp->sk);
		error = sk_setsockopt(tcp->sk, SOL_SOCKET, SO_TIMESTAMPING_NEW,
				      KERNEL_SOCKPTR(&ident), sizeof(ident));
		KUNIT_EXPECT_EQ(test, -EINVAL, error);
		tcp->sk->sk_state = TCP_ESTABLISHED;
		tp->snd_una = 1234;
		tp->write_seq = 5678;
		error = sk_setsockopt(tcp->sk, SOL_SOCKET, SO_TIMESTAMPING_NEW,
				      KERNEL_SOCKPTR(&ident), sizeof(ident));
		KUNIT_EXPECT_EQ(test, 0, error);
		KUNIT_EXPECT_EQ(test, 1234, atomic_read(&tcp->sk->sk_tskey));

		ident.flags |= SOF_TIMESTAMPING_OPT_ID_TCP;
		timestamping.flags = 0;
		KUNIT_EXPECT_EQ(test, 0,
				sk_setsockopt(tcp->sk, SOL_SOCKET,
					      SO_TIMESTAMPING_NEW,
					      KERNEL_SOCKPTR(&timestamping),
					      sizeof(timestamping)));
		error = sk_setsockopt(tcp->sk, SOL_SOCKET, SO_TIMESTAMPING_NEW,
				      KERNEL_SOCKPTR(&ident), sizeof(ident));
		KUNIT_EXPECT_EQ(test, 0, error);
		KUNIT_EXPECT_EQ(test, 5678, atomic_read(&tcp->sk->sk_tskey));
		tcp->sk->sk_state = TCP_CLOSE;
	}
}

static void socket_option_test_rejections(struct kunit *test)
{
	struct socket *sock = socket_option_test_socket(test);
	int value;

	KUNIT_EXPECT_EQ(test, -ENOPROTOOPT,
			socket_option_set(sock, SO_TYPE, 1));
	KUNIT_EXPECT_EQ(test, -EOPNOTSUPP,
			socket_option_set(sock, SO_TXREHASH, 1));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			socket_option_set(sock, SO_BINDTOIFINDEX, -1));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			socket_option_set(sock, SO_BUF_LOCK,
					  SOCK_BUF_LOCK_MASK + 1));

	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_LOCK_FILTER, 1));
	KUNIT_EXPECT_EQ(test, -EPERM,
			socket_option_set(sock, SO_LOCK_FILTER, 0));

	KUNIT_EXPECT_EQ(test, -ENOPROTOOPT,
			socket_option_set(sock, SO_SNDLOWAT, 1));
	KUNIT_EXPECT_EQ(test, 0, socket_option_get(sock, SO_SNDLOWAT, &value));
	KUNIT_EXPECT_EQ(test, 1, value);
}

static void socket_option_test_metadata(struct kunit *test)
{
	u32 meminfo[SK_MEMINFO_VARS] = {};
	struct socket *sock = socket_option_test_socket(test);
	int value, len;

	len = sizeof(meminfo);
	KUNIT_EXPECT_EQ(test, 0,
			sk_getsockopt(sock->sk, SOL_SOCKET, SO_MEMINFO,
				      KERNEL_SOCKPTR(meminfo),
				      KERNEL_SOCKPTR(&len)));
	KUNIT_EXPECT_GT(test, len, 0);
	KUNIT_EXPECT_LE(test, len, sizeof(meminfo));

	KUNIT_EXPECT_EQ(test, 0,
			socket_option_get(sock, SO_BPF_EXTENSIONS, &value));
	KUNIT_EXPECT_GE(test, value, 0);

	sock->sk->sk_err = -ECONNRESET;
	KUNIT_EXPECT_EQ(test, 0, socket_option_get(sock, SO_ERROR, &value));
	KUNIT_EXPECT_EQ(test, -ECONNRESET, value);
	KUNIT_EXPECT_EQ(test, 0, socket_option_get(sock, SO_ERROR, &value));
	KUNIT_EXPECT_EQ(test, 0, value);
}

static void socket_option_test_linger(struct kunit *test)
{
	struct linger set = {
		.l_onoff = 1,
		.l_linger = 3,
	};
	struct linger short_linger = {
		.l_onoff = 1,
		.l_linger = 1,
	};
	struct linger get = {};
	struct socket *sock = socket_option_test_socket(test);
	int len = sizeof(get);

	KUNIT_EXPECT_EQ(test, -EINVAL,
			sk_setsockopt(sock->sk, SOL_SOCKET, SO_LINGER,
				      KERNEL_SOCKPTR(&short_linger),
				      sizeof(short_linger) - 1));
	KUNIT_EXPECT_EQ(test, 0,
			sk_setsockopt(sock->sk, SOL_SOCKET, SO_LINGER,
				      KERNEL_SOCKPTR(&set), sizeof(set)));
	KUNIT_EXPECT_EQ(test, 0,
			sk_getsockopt(sock->sk, SOL_SOCKET, SO_LINGER,
				      KERNEL_SOCKPTR(&get),
				      KERNEL_SOCKPTR(&len)));
	KUNIT_EXPECT_EQ(test, 1, get.l_onoff);
	KUNIT_EXPECT_EQ(test, 3, get.l_linger);

	set.l_onoff = 0;
	len = sizeof(get);
	KUNIT_EXPECT_EQ(test, 0,
			sk_setsockopt(sock->sk, SOL_SOCKET, SO_LINGER,
				      KERNEL_SOCKPTR(&set), sizeof(set)));
	KUNIT_EXPECT_EQ(test, 0,
			sk_getsockopt(sock->sk, SOL_SOCKET, SO_LINGER,
				      KERNEL_SOCKPTR(&get),
				      KERNEL_SOCKPTR(&len)));
	KUNIT_EXPECT_EQ(test, 0, get.l_onoff);

	set.l_onoff = 1;
	set.l_linger = INT_MAX;
	len = sizeof(get);
	KUNIT_EXPECT_EQ(test, 0,
			sk_setsockopt(sock->sk, SOL_SOCKET, SO_LINGER,
				      KERNEL_SOCKPTR(&set), sizeof(set)));
	KUNIT_EXPECT_EQ(test, 0,
			sk_getsockopt(sock->sk, SOL_SOCKET, SO_LINGER,
				      KERNEL_SOCKPTR(&get),
				      KERNEL_SOCKPTR(&len)));
	KUNIT_EXPECT_EQ(test, min_t(long, INT_MAX, MAX_SCHEDULE_TIMEOUT / HZ),
			get.l_linger);
}

static void socket_option_test_transport_state(struct kunit *test)
{
	struct sock_txtime result = {};
	struct sock_txtime txtime = {
		.clockid = CLOCK_MONOTONIC,
		.flags = SOF_TXTIME_DEADLINE_MODE | SOF_TXTIME_REPORT_ERRORS,
	};
	struct linger linger = {
		.l_onoff = 1,
		.l_linger = -1,
	};
	struct socket *tcp;
	struct socket *udp;
	int len = sizeof(result);
	int value;

	tcp = socket_option_test_socket_type(test, SOCK_STREAM, IPPROTO_TCP);
	KUNIT_EXPECT_EQ(test, 0, socket_option_set(tcp, SO_ZEROCOPY, 1));
	KUNIT_EXPECT_EQ(test, 0, socket_option_get(tcp, SO_ZEROCOPY, &value));
	KUNIT_EXPECT_EQ(test, 1, value);

	KUNIT_EXPECT_EQ(test, 0,
			sk_setsockopt(tcp->sk, SOL_SOCKET, SO_LINGER,
				      KERNEL_SOCKPTR(&linger), sizeof(linger)));
	KUNIT_EXPECT_EQ(test, MAX_SCHEDULE_TIMEOUT, tcp->sk->sk_lingertime);

	tcp->sk->sk_pacing_rate = 1000000;
	KUNIT_EXPECT_EQ(test, 0,
			socket_option_set(tcp, SO_MAX_PACING_RATE, 1000));
	KUNIT_EXPECT_EQ(test, 1000, tcp->sk->sk_pacing_rate);
	KUNIT_EXPECT_EQ(test, 0,
			socket_option_set(tcp, SO_MAX_PACING_RATE, 2000000));
	KUNIT_EXPECT_EQ(test, 1000, tcp->sk->sk_pacing_rate);
	KUNIT_EXPECT_EQ(test, 0,
			socket_option_set(tcp, SO_MAX_PACING_RATE, -2));
	KUNIT_EXPECT_EQ(test, (unsigned int)-2, tcp->sk->sk_max_pacing_rate);
	KUNIT_EXPECT_EQ(test, SK_PACING_NEEDED, tcp->sk->sk_pacing_status);
	KUNIT_EXPECT_EQ(test, 0,
			socket_option_set(tcp, SO_MAX_PACING_RATE, -1));
	KUNIT_EXPECT_EQ(test, ~0UL, tcp->sk->sk_max_pacing_rate);

	udp = socket_option_test_socket(test);
	KUNIT_EXPECT_EQ(test, 0,
			sk_setsockopt(udp->sk, SOL_SOCKET, SO_TXTIME,
				      KERNEL_SOCKPTR(&txtime), sizeof(txtime)));
	KUNIT_EXPECT_EQ(test, 0,
			sk_getsockopt(udp->sk, SOL_SOCKET, SO_TXTIME,
				      KERNEL_SOCKPTR(&result),
				      KERNEL_SOCKPTR(&len)));
	KUNIT_EXPECT_EQ(test, CLOCK_MONOTONIC, result.clockid);
	KUNIT_EXPECT_EQ(test,
			SOF_TXTIME_DEADLINE_MODE | SOF_TXTIME_REPORT_ERRORS,
			result.flags);
}

static void socket_option_test_worker(struct work_struct *work)
{
	struct socket_option_test_worker *worker;
	struct socket *sock = NULL;
	int error, i, value;

	worker = container_of(work, struct socket_option_test_worker, work);
	error = sock_create_kern(&init_net, AF_INET, SOCK_DGRAM, IPPROTO_UDP,
				 &sock);
	if (error)
		goto out;

	for (i = 0; i < SOCKET_OPTION_TEST_LOOPS; i++) {
		error = socket_option_set(sock, SO_RCVMARK, i & 1);
		if (error)
			goto out;
		error = socket_option_get(sock, SO_RCVMARK, &value);
		if (error || value != (i & 1))
			goto out;
	}

out:
	if (error)
		atomic_inc(&worker->errors);
	if (sock)
		sock_release(sock);
	complete(&worker->done);
}

static void socket_option_test_concurrent(struct kunit *test)
{
	struct socket_option_test_worker workers[SOCKET_OPTION_TEST_WORKERS];
	struct socket_option_test_worker *worker;
	unsigned long remaining, timeout = SOCKET_OPTION_TEST_TIMEOUT;
	int i, errors = 0;

	for (i = 0; i < SOCKET_OPTION_TEST_WORKERS; i++) {
		worker = &workers[i];
		init_completion(&worker->done);
		atomic_set(&worker->errors, 0);
		INIT_WORK(&worker->work, socket_option_test_worker);
		queue_work(system_wq, &worker->work);
	}

	for (i = 0; i < SOCKET_OPTION_TEST_WORKERS; i++) {
		remaining =
			wait_for_completion_timeout(&workers[i].done, timeout);
		KUNIT_EXPECT_GT(test, remaining, 0);
		errors += atomic_read(&workers[i].errors);
	}
	KUNIT_EXPECT_EQ(test, 0, errors);
}

#ifdef CONFIG_RUST_SOCKET_OPTION_STATE
static void socket_option_test_failure_injection(struct kunit *test)
{
	struct socket *sock = socket_option_test_socket(test);
	unsigned int count, stage;
	int error;

	rust_socket_option_test_reset();
	rust_socket_option_test_fail_next(RUST_SOCKET_OPTION_STAGE_SET_ENTRY);
	error = socket_option_set(sock, SO_DONTROUTE, 1);
	KUNIT_EXPECT_EQ(test, -EIO, error);
	count = rust_socket_option_test_failure_count();
	KUNIT_EXPECT_EQ(test, 1, count);

	rust_socket_option_test_reset();
	rust_socket_option_test_fail_next(RUST_SOCKET_OPTION_STAGE_SET_COPY);
	KUNIT_EXPECT_EQ(test, -EIO, socket_option_set(sock, SO_DONTROUTE, 1));
	KUNIT_EXPECT_EQ(test, 1, rust_socket_option_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_DONTROUTE, 1));

	rust_socket_option_test_reset();
	rust_socket_option_test_fail_next(RUST_SOCKET_OPTION_STAGE_SET_LOCKED);
	KUNIT_EXPECT_EQ(test, -EIO, socket_option_set(sock, SO_DONTROUTE, 1));
	KUNIT_EXPECT_EQ(test, 1, rust_socket_option_test_failure_count());

	rust_socket_option_test_reset();
	rust_socket_option_test_fail_next(RUST_SOCKET_OPTION_STAGE_SET_BUFFER);
	KUNIT_EXPECT_EQ(test, -EIO, socket_option_set(sock, SO_SNDBUF, 8192));
	KUNIT_EXPECT_EQ(test, 1, rust_socket_option_test_failure_count());

	rust_socket_option_test_reset();
	stage = RUST_SOCKET_OPTION_STAGE_SET_TIMESTAMP;
	rust_socket_option_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -EIO,
			socket_option_set(sock, SO_TIMESTAMP_NEW, 1));
	KUNIT_EXPECT_EQ(test, 1, rust_socket_option_test_failure_count());

	rust_socket_option_test_reset();
	rust_socket_option_test_fail_next(RUST_SOCKET_OPTION_STAGE_SET_RELEASE);
	KUNIT_EXPECT_EQ(test, -EIO, socket_option_set(sock, SO_DONTROUTE, 1));
	KUNIT_EXPECT_EQ(test, 1, rust_socket_option_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0, socket_option_set(sock, SO_DONTROUTE, 1));

	rust_socket_option_test_reset();
	rust_socket_option_test_fail_next(RUST_SOCKET_OPTION_STAGE_GET_ENTRY);
	KUNIT_EXPECT_EQ(test, -EIO,
			socket_option_get(sock, SO_DONTROUTE, &error));
	KUNIT_EXPECT_EQ(test, 1, rust_socket_option_test_failure_count());

	rust_socket_option_test_reset();
	rust_socket_option_test_fail_next(RUST_SOCKET_OPTION_STAGE_GET_LOOKUP);
	KUNIT_EXPECT_EQ(test, -EIO,
			socket_option_get(sock, SO_DONTROUTE, &error));
	KUNIT_EXPECT_EQ(test, 1, rust_socket_option_test_failure_count());

	rust_socket_option_test_reset();
	stage = RUST_SOCKET_OPTION_STAGE_GET_PUBLISH;
	rust_socket_option_test_fail_next(stage);
	error = socket_option_get(sock, SO_BROADCAST, &error);
	KUNIT_EXPECT_EQ(test, -EIO, error);
	count = rust_socket_option_test_count(stage);
	KUNIT_EXPECT_EQ(test, 1, count);
	KUNIT_EXPECT_EQ(test, 1, rust_socket_option_test_failure_count());
	rust_socket_option_test_reset();
}
#endif

static struct kunit_case socket_option_test_cases[] = {
	KUNIT_CASE(socket_option_test_basic_flags),
	KUNIT_CASE(socket_option_test_buffers),
	KUNIT_CASE(socket_option_test_identity),
	KUNIT_CASE(socket_option_test_timeout),
	KUNIT_CASE(socket_option_test_timeout_errors),
	KUNIT_CASE(socket_option_test_lengths),
	KUNIT_CASE(socket_option_test_bind_index),
	KUNIT_CASE(socket_option_test_bind_device),
	KUNIT_CASE(socket_option_test_ancillary),
	KUNIT_CASE(socket_option_test_unix_ancillary),
	KUNIT_CASE(socket_option_test_timestamping),
	KUNIT_CASE(socket_option_test_rejections),
	KUNIT_CASE(socket_option_test_metadata),
	KUNIT_CASE(socket_option_test_linger),
	KUNIT_CASE(socket_option_test_transport_state),
	KUNIT_CASE(socket_option_test_concurrent),
#ifdef CONFIG_RUST_SOCKET_OPTION_STATE
	KUNIT_CASE(socket_option_test_failure_injection),
#endif
	{}
};

static struct kunit_suite socket_option_test_suite = {
	.name = "socket_option_state",
	.test_cases = socket_option_test_cases,
};

kunit_test_suite(socket_option_test_suite);

MODULE_DESCRIPTION("KUnit tests for generic socket option state");
MODULE_LICENSE("GPL");
