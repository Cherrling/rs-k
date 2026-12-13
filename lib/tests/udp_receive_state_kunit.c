// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <asm/ioctls.h>
#include <linux/completion.h>
#include <linux/in.h>
#include <linux/in6.h>
#include <linux/kthread.h>
#include <linux/net.h>
#include <linux/rtnetlink.h>
#include <linux/sockios.h>
#include <linux/udp-receive-state-rust.h>
#include <net/ip.h>
#include <net/net_namespace.h>
#include <net/sock.h>
#include <net/udp.h>

#define UDP_RECEIVE_WORKERS 4
#define UDP_RECEIVE_ITERATIONS 32
#define UDP_RECEIVE_TIMEOUT_MS 1000
#define UDP_RECEIVE_PAYLOAD "udp-receive-kunit"

struct udp_receive_worker {
	struct completion done;
	unsigned int errors;
};

static atomic_t udp_receive_actor_calls;

static void udp_receive_release_socket(void *data)
{
	struct socket *socket = data;

	sock_release(socket);
}

static struct socket *udp_receive_socket(struct kunit *test)
{
	struct socket *socket;
	int ret;

	ret = sock_create_kern(&init_net, AF_INET, SOCK_DGRAM, IPPROTO_UDP,
			       &socket);
	KUNIT_ASSERT_EQ(test, 0, ret);
	WRITE_ONCE(socket->sk->sk_sndbuf, 64 * 1024);
	WRITE_ONCE(socket->sk->sk_rcvbuf, 64 * 1024);
	WRITE_ONCE(socket->sk->sk_sndtimeo, MAX_SCHEDULE_TIMEOUT);
	WRITE_ONCE(socket->sk->sk_rcvtimeo, MAX_SCHEDULE_TIMEOUT);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, udp_receive_release_socket,
					 socket));
	return socket;
}

static int udp_receive_open_loopback(struct kunit *test)
{
	bool opened = false;
	int ret;

	rtnl_lock();
	if (!(init_net.loopback_dev->flags & IFF_UP)) {
		ret = dev_open(init_net.loopback_dev, NULL);
		opened = true;
	} else {
		ret = 0;
	}
	rtnl_unlock();
	KUNIT_ASSERT_EQ(test, 0, ret);
	if (opened)
		msleep(20);
	return ret;
}

static struct socket *udp_receive_receiver(struct kunit *test,
					   struct sockaddr_in *address)
{
	struct socket *socket;

	memset(address, 0, sizeof(*address));
	address->sin_family = AF_INET;
	address->sin_addr.s_addr = htonl(INADDR_LOOPBACK);
	socket = udp_receive_socket(test);
	KUNIT_ASSERT_EQ(test, 0,
			kernel_bind(socket, (struct sockaddr_unsized *)address,
				    sizeof(*address)));
	KUNIT_ASSERT_EQ(test, sizeof(*address),
			kernel_getsockname(socket, (struct sockaddr *)address));
	KUNIT_ASSERT_NE(test, 0, address->sin_port);
	return socket;
}

static int udp_receive_send(struct socket *socket,
			    const struct sockaddr_in *destination,
			    const void *payload, size_t len)
{
	struct kvec vec = {
		.iov_base = (void *)payload,
		.iov_len = len,
	};
	struct msghdr msg = {
		.msg_name = (void *)destination,
		.msg_namelen = sizeof(*destination),
	};

	return kernel_sendmsg(socket, &msg, &vec, 1, len);
}

static int udp_receive_message(struct socket *socket, void *buffer,
			       size_t capacity, int flags, int *msg_flags)
{
	struct kvec vec = {
		.iov_base = buffer,
		.iov_len = capacity,
	};
	struct msghdr msg = {};
	int ret;

	ret = kernel_recvmsg(socket, &msg, &vec, 1, capacity, flags);
	*msg_flags = msg.msg_flags;
	return ret;
}

static int udp_receive_actor(struct sock *sk, struct sk_buff *skb)
{
	int len = skb->len;

	atomic_inc(&udp_receive_actor_calls);
	kfree_skb(skb);
	return len;
}

#ifdef CONFIG_RUST_UDP_RECEIVE_STATE
static unsigned int udp_receive_event(unsigned int event)
{
	return rust_udp_receive_test_event_count(event);
}
#endif

static void udp_receive_loopback(struct kunit *test)
{
	struct sockaddr_in address;
	struct socket *receiver;
	struct socket *sender;
	char buffer[32] = {};
	int msg_flags = 0;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, udp_receive_open_loopback(test));
#ifdef CONFIG_RUST_UDP_RECEIVE_STATE
	rust_udp_receive_test_reset();
#endif
	receiver = udp_receive_receiver(test, &address);
	sender = udp_receive_socket(test);
	KUNIT_ASSERT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD),
			udp_receive_send(sender, &address, UDP_RECEIVE_PAYLOAD,
					 sizeof(UDP_RECEIVE_PAYLOAD)));
	ret = udp_receive_message(receiver, buffer, sizeof(buffer),
				  MSG_DONTWAIT, &msg_flags);
	KUNIT_ASSERT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD), ret);
	KUNIT_EXPECT_MEMEQ(test, buffer, UDP_RECEIVE_PAYLOAD, ret);
	KUNIT_EXPECT_EQ(test, 0, msg_flags & MSG_TRUNC);
#ifdef CONFIG_RUST_UDP_RECEIVE_STATE
	KUNIT_EXPECT_GE(test, udp_receive_event(RUST_UDP_RECEIVE_EVENT_RECVMSG),
			1);
	KUNIT_EXPECT_GE(test, udp_receive_event(RUST_UDP_RECEIVE_EVENT_CONSUME),
			1);
#endif
}

static void udp_receive_peek(struct kunit *test)
{
	struct sockaddr_in address;
	struct socket *receiver;
	struct socket *sender;
	char prefix[5] = {};
	char buffer[32] = {};
	int msg_flags = 0;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, udp_receive_open_loopback(test));
#ifdef CONFIG_RUST_UDP_RECEIVE_STATE
	rust_udp_receive_test_reset();
#endif
	receiver = udp_receive_receiver(test, &address);
	sender = udp_receive_socket(test);
	KUNIT_ASSERT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD),
			udp_receive_send(sender, &address, UDP_RECEIVE_PAYLOAD,
					 sizeof(UDP_RECEIVE_PAYLOAD)));
	ret = udp_receive_message(receiver, prefix, 4, MSG_DONTWAIT | MSG_PEEK,
				  &msg_flags);
	KUNIT_ASSERT_EQ(test, 4, ret);
	KUNIT_EXPECT_MEMEQ(test, prefix, UDP_RECEIVE_PAYLOAD, ret);
	KUNIT_EXPECT_NE(test, 0, msg_flags & MSG_TRUNC);
	ret = udp_receive_message(receiver, buffer, sizeof(buffer),
				  MSG_DONTWAIT, &msg_flags);
	KUNIT_ASSERT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD), ret);
	KUNIT_EXPECT_MEMEQ(test, buffer, UDP_RECEIVE_PAYLOAD, ret);
	KUNIT_EXPECT_EQ(test, 0, msg_flags & MSG_TRUNC);
#ifdef CONFIG_RUST_UDP_RECEIVE_STATE
	KUNIT_EXPECT_GE(test, udp_receive_event(RUST_UDP_RECEIVE_EVENT_PEEK),
			1);
#endif
}

static void udp_receive_truncate(struct kunit *test)
{
	struct sockaddr_in address;
	struct socket *receiver;
	struct socket *sender;
	char prefix[5] = {};
	char empty[4] = {};
	int msg_flags = 0;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, udp_receive_open_loopback(test));
	receiver = udp_receive_receiver(test, &address);
	sender = udp_receive_socket(test);
	KUNIT_ASSERT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD),
			udp_receive_send(sender, &address, UDP_RECEIVE_PAYLOAD,
					 sizeof(UDP_RECEIVE_PAYLOAD)));
	ret = udp_receive_message(receiver, prefix, 4, MSG_DONTWAIT,
				  &msg_flags);
	KUNIT_ASSERT_EQ(test, 4, ret);
	KUNIT_EXPECT_MEMEQ(test, prefix, UDP_RECEIVE_PAYLOAD, ret);
	KUNIT_EXPECT_NE(test, 0, msg_flags & MSG_TRUNC);
	ret = udp_receive_message(receiver, empty, sizeof(empty), MSG_DONTWAIT,
				  &msg_flags);
	KUNIT_EXPECT_EQ(test, -EAGAIN, ret);
	KUNIT_ASSERT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD),
			udp_receive_send(sender, &address, UDP_RECEIVE_PAYLOAD,
					 sizeof(UDP_RECEIVE_PAYLOAD)));
	ret = udp_receive_message(receiver, prefix, 4, MSG_DONTWAIT | MSG_TRUNC,
				  &msg_flags);
	KUNIT_EXPECT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD), ret);
	KUNIT_EXPECT_MEMEQ(test, prefix, UDP_RECEIVE_PAYLOAD, 4);
}

static void udp_receive_ioctl(struct kunit *test)
{
	struct sockaddr_in address;
	struct socket *receiver;
	struct socket *sender;
	char buffer[32] = {};
	int queued = -1;

	KUNIT_ASSERT_EQ(test, 0, udp_receive_open_loopback(test));
	receiver = udp_receive_receiver(test, &address);
	sender = udp_receive_socket(test);
	KUNIT_ASSERT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD),
			udp_receive_send(sender, &address, UDP_RECEIVE_PAYLOAD,
					 sizeof(UDP_RECEIVE_PAYLOAD)));
	KUNIT_EXPECT_EQ(test, 0, udp_ioctl(receiver->sk, SIOCINQ, &queued));
	KUNIT_EXPECT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD), queued);
	KUNIT_EXPECT_EQ(test, 0, udp_ioctl(receiver->sk, SIOCOUTQ, &queued));
	KUNIT_EXPECT_EQ(test, 0, queued);
	KUNIT_EXPECT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD),
			udp_receive_message(receiver, buffer, sizeof(buffer),
					    MSG_DONTWAIT, &queued));
}

static void udp_receive_read_skb(struct kunit *test)
{
	struct sockaddr_in address;
	struct socket *receiver;
	struct socket *sender;

	KUNIT_ASSERT_EQ(test, 0, udp_receive_open_loopback(test));
	receiver = udp_receive_receiver(test, &address);
	sender = udp_receive_socket(test);
	atomic_set(&udp_receive_actor_calls, 0);
	KUNIT_ASSERT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD),
			udp_receive_send(sender, &address, UDP_RECEIVE_PAYLOAD,
					 sizeof(UDP_RECEIVE_PAYLOAD)));
	KUNIT_EXPECT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD),
			udp_read_skb(receiver->sk, udp_receive_actor));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&udp_receive_actor_calls));
}

#if IS_ENABLED(CONFIG_IPV6)
static void udp_receive_ipv6(struct kunit *test)
{
	struct sockaddr_in6 address = {
		.sin6_family = AF_INET6,
		.sin6_addr = IN6ADDR_LOOPBACK_INIT,
	};
	struct socket *receiver;
	struct socket *sender;
	struct kvec vec = {
		.iov_base = (void *)UDP_RECEIVE_PAYLOAD,
		.iov_len = sizeof(UDP_RECEIVE_PAYLOAD),
	};
	struct msghdr msg = {
		.msg_name = &address,
		.msg_namelen = sizeof(address),
	};
	char buffer[32] = {};
	int queued = -1;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, udp_receive_open_loopback(test));
#ifdef CONFIG_RUST_UDP_RECEIVE_STATE
	rust_udp_receive_test_reset();
#endif
	KUNIT_ASSERT_EQ(test, 0,
			sock_create_kern(&init_net, AF_INET6, SOCK_DGRAM,
					 IPPROTO_UDP, &receiver));
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, udp_receive_release_socket,
					 receiver));
	WRITE_ONCE(receiver->sk->sk_rcvbuf, 64 * 1024);
	WRITE_ONCE(receiver->sk->sk_rcvtimeo, MAX_SCHEDULE_TIMEOUT);
	KUNIT_ASSERT_EQ(test, 0,
			kernel_bind(receiver,
				    (struct sockaddr_unsized *)&address,
				    sizeof(address)));
	KUNIT_ASSERT_EQ(test, sizeof(address),
			kernel_getsockname(receiver,
					   (struct sockaddr *)&address));
	KUNIT_ASSERT_NE(test, 0, address.sin6_port);

	KUNIT_ASSERT_EQ(test, 0,
			sock_create_kern(&init_net, AF_INET6, SOCK_DGRAM,
					 IPPROTO_UDP, &sender));
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, udp_receive_release_socket,
					 sender));
	WRITE_ONCE(sender->sk->sk_sndbuf, 64 * 1024);
	WRITE_ONCE(sender->sk->sk_sndtimeo, MAX_SCHEDULE_TIMEOUT);
	KUNIT_ASSERT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD),
			kernel_sendmsg(sender, &msg, &vec, 1,
				       sizeof(UDP_RECEIVE_PAYLOAD)));
	KUNIT_EXPECT_EQ(test, 0, udp_ioctl(receiver->sk, SIOCINQ, &queued));
	KUNIT_EXPECT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD), queued);
	vec.iov_base = buffer;
	vec.iov_len = sizeof(buffer);
	memset(&msg, 0, sizeof(msg));
	ret = kernel_recvmsg(receiver, &msg, &vec, 1, sizeof(buffer),
			     MSG_DONTWAIT);
	KUNIT_EXPECT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD), ret);
	KUNIT_EXPECT_MEMEQ(test, buffer, UDP_RECEIVE_PAYLOAD, ret);
#ifdef CONFIG_RUST_UDP_RECEIVE_STATE
	KUNIT_EXPECT_GE(test, udp_receive_event(RUST_UDP_RECEIVE_EVENT_CONSUME),
			1);
#endif
}
#endif

#ifdef CONFIG_RUST_UDP_RECEIVE_STATE
static void udp_receive_failure(struct kunit *test)
{
	struct sockaddr_in address;
	struct socket *receiver;
	struct socket *sender;
	unsigned long inerrors;
	char buffer[32] = {};
	int msg_flags = 0;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, udp_receive_open_loopback(test));
	receiver = udp_receive_receiver(test, &address);
	sender = udp_receive_socket(test);
	rust_udp_receive_test_reset();
	inerrors =
		snmp_fold_field(init_net.mib.udp_statistics, UDP_MIB_INERRORS);
	rust_udp_receive_test_fail_next(RUST_UDP_RECEIVE_FAIL_COPY);
	KUNIT_ASSERT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD),
			udp_receive_send(sender, &address, UDP_RECEIVE_PAYLOAD,
					 sizeof(UDP_RECEIVE_PAYLOAD)));
	ret = udp_receive_message(receiver, buffer, sizeof(buffer),
				  MSG_DONTWAIT, &msg_flags);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_EQ(test, 1, rust_udp_receive_test_failure_count());
	KUNIT_EXPECT_GE(test, udp_receive_event(RUST_UDP_RECEIVE_EVENT_FAILURE),
			1);
	KUNIT_EXPECT_EQ(test, inerrors + 1,
			snmp_fold_field(init_net.mib.udp_statistics,
					UDP_MIB_INERRORS));
	rust_udp_receive_test_reset();
}

static void udp_receive_enqueue_failure(struct kunit *test)
{
	struct sockaddr_in address;
	struct socket *receiver;
	struct socket *sender;
	unsigned long inerrors;
	unsigned long rcvbuferrors;
	char buffer[32] = {};
	int msg_flags = 0;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, udp_receive_open_loopback(test));
	receiver = udp_receive_receiver(test, &address);
	sender = udp_receive_socket(test);
	rust_udp_receive_test_reset();
	inerrors =
		snmp_fold_field(init_net.mib.udp_statistics, UDP_MIB_INERRORS);
	rcvbuferrors = snmp_fold_field(init_net.mib.udp_statistics,
				       UDP_MIB_RCVBUFERRORS);
	rust_udp_receive_test_fail_next(RUST_UDP_RECEIVE_FAIL_ENQUEUE);
	KUNIT_ASSERT_EQ(test, sizeof(UDP_RECEIVE_PAYLOAD),
			udp_receive_send(sender, &address, UDP_RECEIVE_PAYLOAD,
					 sizeof(UDP_RECEIVE_PAYLOAD)));
	ret = udp_receive_message(receiver, buffer, sizeof(buffer),
				  MSG_DONTWAIT, &msg_flags);
	KUNIT_EXPECT_EQ(test, -EAGAIN, ret);
	KUNIT_EXPECT_EQ(test, 1, rust_udp_receive_test_failure_count());
	KUNIT_EXPECT_GE(test, udp_receive_event(RUST_UDP_RECEIVE_EVENT_FAILURE),
			1);
	KUNIT_EXPECT_GE(test, udp_receive_event(RUST_UDP_RECEIVE_EVENT_DROP),
			1);
	KUNIT_EXPECT_EQ(test, inerrors + 1,
			snmp_fold_field(init_net.mib.udp_statistics,
					UDP_MIB_INERRORS));
	KUNIT_EXPECT_EQ(test, rcvbuferrors + 1,
			snmp_fold_field(init_net.mib.udp_statistics,
					UDP_MIB_RCVBUFERRORS));
}
#endif

static int udp_receive_worker_thread(void *data)
{
	struct udp_receive_worker *worker = data;
	struct sockaddr_in address = {
		.sin_family = AF_INET,
		.sin_addr.s_addr = htonl(INADDR_LOOPBACK),
	};
	struct socket *socket;
	char buffer[32] = {};
	unsigned int iteration;
	int ret;

	ret = sock_create_kern(&init_net, AF_INET, SOCK_DGRAM, IPPROTO_UDP,
			       &socket);
	if (ret) {
		worker->errors++;
		goto out;
	}
	WRITE_ONCE(socket->sk->sk_sndbuf, 64 * 1024);
	WRITE_ONCE(socket->sk->sk_rcvbuf, 64 * 1024);
	WRITE_ONCE(socket->sk->sk_sndtimeo, MAX_SCHEDULE_TIMEOUT);
	WRITE_ONCE(socket->sk->sk_rcvtimeo, MAX_SCHEDULE_TIMEOUT);
	ret = kernel_bind(socket, (struct sockaddr_unsized *)&address,
			  sizeof(address));
	if (ret)
		worker->errors++;
	ret = kernel_getsockname(socket, (struct sockaddr *)&address);
	if (ret != sizeof(address))
		worker->errors++;
	ret = kernel_connect(socket, (struct sockaddr_unsized *)&address,
			     sizeof(address), 0);
	if (ret)
		worker->errors++;

	for (iteration = 0; iteration < UDP_RECEIVE_ITERATIONS; iteration++) {
		struct kvec vec = {
			.iov_base = (void *)UDP_RECEIVE_PAYLOAD,
			.iov_len = sizeof(UDP_RECEIVE_PAYLOAD),
		};
		struct msghdr msg = {};

		ret = kernel_sendmsg(socket, &msg, &vec, 1,
				     sizeof(UDP_RECEIVE_PAYLOAD));
		if (ret != sizeof(UDP_RECEIVE_PAYLOAD))
			worker->errors++;
		vec.iov_base = buffer;
		vec.iov_len = sizeof(buffer);
		memset(&msg, 0, sizeof(msg));
		ret = kernel_recvmsg(socket, &msg, &vec, 1, sizeof(buffer), 0);
		if (ret != sizeof(UDP_RECEIVE_PAYLOAD))
			worker->errors++;
		if (ret > 0 && memcmp(buffer, UDP_RECEIVE_PAYLOAD,
				      sizeof(UDP_RECEIVE_PAYLOAD)))
			worker->errors++;
		cond_resched();
	}
	sock_release(socket);
out:
	complete(&worker->done);
	return 0;
}

static void udp_receive_concurrent(struct kunit *test)
{
	struct udp_receive_worker workers[UDP_RECEIVE_WORKERS] = {};
	struct task_struct *tasks[UDP_RECEIVE_WORKERS] = {};
	bool timed_out = false;
	unsigned int index;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, udp_receive_open_loopback(test));
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(udp_receive_worker_thread,
					   &workers[index], "udp-receive-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 UDP_RECEIVE_TIMEOUT_MS * HZ /
							 1000))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		ret = kthread_stop_put(tasks[index]);
		KUNIT_EXPECT_EQ(test, 0, ret);
		KUNIT_EXPECT_EQ(test, 0, workers[index].errors);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case udp_receive_test_cases[] = {
	KUNIT_CASE(udp_receive_loopback),
	KUNIT_CASE(udp_receive_peek),
	KUNIT_CASE(udp_receive_truncate),
	KUNIT_CASE(udp_receive_ioctl),
	KUNIT_CASE(udp_receive_read_skb),
#if IS_ENABLED(CONFIG_IPV6)
	KUNIT_CASE(udp_receive_ipv6),
#endif
#ifdef CONFIG_RUST_UDP_RECEIVE_STATE
	KUNIT_CASE(udp_receive_failure),
	KUNIT_CASE(udp_receive_enqueue_failure),
#endif
	KUNIT_CASE(udp_receive_concurrent),
	{}
};

static struct kunit_suite udp_receive_test_suite = {
	.name = "udp_receive_state",
	.test_cases = udp_receive_test_cases,
};

kunit_test_suite(udp_receive_test_suite);
