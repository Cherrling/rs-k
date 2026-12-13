// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/etherdevice.h>
#include <linux/in.h>
#include <linux/kthread.h>
#include <linux/net.h>
#include <linux/rtnetlink.h>
#include <linux/udp-core-rust.h>
#include <linux/udp-send-state-rust.h>
#include <net/ip.h>
#include <net/net_namespace.h>
#include <net/sock.h>
#include <net/udp.h>

#define UDP_SEND_WORKERS 4
#define UDP_SEND_ITERATIONS 64
#define UDP_SEND_TIMEOUT_MS 1000
#define UDP_SEND_PAYLOAD "udp-send-kunit"

struct udp_send_worker {
	struct completion done;
	struct sockaddr_in destination;
	unsigned int errors;
};

enum udp_send_mode {
	UDP_SEND_MODE_SINGLE,
	UDP_SEND_MODE_CORK,
	UDP_SEND_MODE_FLUSH,
	UDP_SEND_MODE_SPLICE,
	UDP_SEND_MODE_FAILURE,
};

struct udp_send_run {
	struct completion done;
	struct sockaddr_in destination;
	enum udp_send_mode mode;
	int ret;
	int stage;
};

static void udp_send_release_socket(void *data)
{
	struct socket *socket = data;

	sock_release(socket);
}

static struct socket *udp_send_socket(struct kunit *test)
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
			kunit_add_action(test, udp_send_release_socket,
					 socket));
	return socket;
}

static int udp_send_open_loopback(struct kunit *test)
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

static struct socket *udp_send_receiver(struct kunit *test,
					struct sockaddr_in *address)
{
	struct socket *socket;

	memset(address, 0, sizeof(*address));
	address->sin_family = AF_INET;
	address->sin_addr.s_addr = htonl(INADDR_LOOPBACK);
	socket = udp_send_socket(test);
	KUNIT_ASSERT_EQ(test, 0,
			kernel_bind(socket, (struct sockaddr_unsized *)address,
				    sizeof(*address)));
	KUNIT_ASSERT_EQ(test, sizeof(*address),
			kernel_getsockname(socket, (struct sockaddr *)address));
	KUNIT_ASSERT_NE(test, 0, address->sin_port);
	return socket;
}

static int udp_send_message(struct socket *socket, const void *data, size_t len,
			    int flags)
{
	struct kvec vec = {
		.iov_base = (void *)data,
		.iov_len = len,
	};
	struct msghdr msg = {
		.msg_flags = flags,
	};

	return kernel_sendmsg(socket, &msg, &vec, 1, len);
}

#ifdef CONFIG_RUST_UDP_SEND_STATE
static unsigned int udp_send_event(unsigned int event)
{
	return rust_udp_send_test_event_count(event);
}
#endif

static int udp_send_run_thread(void *data)
{
	struct udp_send_run *run = data;
	struct socket *socket;
	int enable = 1;
	int disable = 0;
	int ret;

	ret = sock_create_kern(&init_net, AF_INET, SOCK_DGRAM, IPPROTO_UDP,
			       &socket);
	if (ret) {
		run->stage = 1;
		goto out;
	}
	WRITE_ONCE(socket->sk->sk_sndbuf, 64 * 1024);
	WRITE_ONCE(socket->sk->sk_rcvbuf, 64 * 1024);
	WRITE_ONCE(socket->sk->sk_sndtimeo, MAX_SCHEDULE_TIMEOUT);
	WRITE_ONCE(socket->sk->sk_rcvtimeo, MAX_SCHEDULE_TIMEOUT);
	ret = kernel_connect(socket,
			     (struct sockaddr_unsized *)&run->destination,
			     sizeof(run->destination), 0);
	if (ret) {
		run->stage = 2;
		goto out_release;
	}
	run->stage = 3;

	switch (run->mode) {
	case UDP_SEND_MODE_SINGLE:
		ret = udp_send_message(socket, UDP_SEND_PAYLOAD,
				       sizeof(UDP_SEND_PAYLOAD), 0);
		break;
	case UDP_SEND_MODE_CORK:
		ret = do_sock_setsockopt(socket, false, SOL_UDP, UDP_CORK,
					 KERNEL_SOCKPTR(&enable),
					 sizeof(enable));
		if (ret)
			break;
		ret = udp_send_message(socket, "cork-", 5, 0);
		if (ret != 5)
			break;
		ret = udp_send_message(socket, "state", 5, 0);
		if (ret != 5)
			break;
		ret = do_sock_setsockopt(socket, false, SOL_UDP, UDP_CORK,
					 KERNEL_SOCKPTR(&disable),
					 sizeof(disable));
		break;
	case UDP_SEND_MODE_FLUSH:
		ret = udp_send_message(socket, UDP_SEND_PAYLOAD,
				       sizeof(UDP_SEND_PAYLOAD), MSG_MORE);
		if (ret == sizeof(UDP_SEND_PAYLOAD)) {
			lock_sock(socket->sk);
			udp_flush_pending_frames(socket->sk);
			release_sock(socket->sk);
		}
		break;
	case UDP_SEND_MODE_SPLICE:
		ret = udp_send_message(socket, UDP_SEND_PAYLOAD,
				       sizeof(UDP_SEND_PAYLOAD), MSG_MORE);
		if (ret == sizeof(UDP_SEND_PAYLOAD))
			udp_splice_eof(socket);
		break;
	case UDP_SEND_MODE_FAILURE:
#ifdef CONFIG_RUST_UDP_SEND_STATE
		rust_udp_send_test_reset();
		rust_udp_send_test_fail_next(RUST_UDP_SEND_FAIL_EMIT);
#endif
		ret = udp_send_message(socket, UDP_SEND_PAYLOAD,
				       sizeof(UDP_SEND_PAYLOAD), 0);
		break;
	}

out_release:
	sock_release(socket);
out:
	run->ret = ret;
	complete(&run->done);
	return 0;
}

static int udp_send_run(struct sockaddr_in *destination,
			enum udp_send_mode mode, int *stage)
{
	struct udp_send_run run = {
		.destination = *destination,
		.mode = mode,
	};
	struct task_struct *task;
	int ret;

	init_completion(&run.done);
	task = kthread_run(udp_send_run_thread, &run, "udp-send-run");
	if (IS_ERR(task))
		return PTR_ERR(task);
	get_task_struct(task);
	if (!wait_for_completion_timeout(&run.done,
					 UDP_SEND_TIMEOUT_MS * HZ / 1000))
		ret = -ETIMEDOUT;
	else
		ret = run.ret;
	*stage = run.stage;
	kthread_stop_put(task);
	return ret;
}

static void udp_send_loopback(struct kunit *test)
{
	struct sockaddr_in address;
	int ret;
	int stage;
#ifdef CONFIG_RUST_UDP_SEND_STATE
	unsigned int events;
#endif

	KUNIT_ASSERT_EQ(test, 0, udp_send_open_loopback(test));
#ifdef CONFIG_RUST_UDP_SEND_STATE
	rust_udp_send_test_reset();
#endif
	udp_send_receiver(test, &address);
	ret = udp_send_run(&address, UDP_SEND_MODE_SINGLE, &stage);
	KUNIT_EXPECT_EQ(test, 3, stage);
	KUNIT_ASSERT_EQ(test, sizeof(UDP_SEND_PAYLOAD), ret);
#ifdef CONFIG_RUST_UDP_SEND_STATE
	events = udp_send_event(RUST_UDP_SEND_EVENT_SEND);
	KUNIT_EXPECT_GE(test, events, 1);
	events = udp_send_event(RUST_UDP_SEND_EVENT_OUT_DATAGRAM);
	KUNIT_EXPECT_GE(test, events, 1);
#endif
}

static void udp_send_cork(struct kunit *test)
{
	struct sockaddr_in address;
	int ret;
	int stage;
#ifdef CONFIG_RUST_UDP_SEND_STATE
	unsigned int events;
#endif

	KUNIT_ASSERT_EQ(test, 0, udp_send_open_loopback(test));
	udp_send_receiver(test, &address);
	ret = udp_send_run(&address, UDP_SEND_MODE_CORK, &stage);
	KUNIT_EXPECT_EQ(test, 3, stage);
	KUNIT_ASSERT_EQ(test, 0, ret);
#ifdef CONFIG_RUST_UDP_SEND_STATE
	events = udp_send_event(RUST_UDP_SEND_EVENT_PUSH);
	KUNIT_EXPECT_GE(test, events, 1);
#endif
}

static void udp_send_flush(struct kunit *test)
{
	struct sockaddr_in address;
	int ret;
	int stage;
#ifdef CONFIG_RUST_UDP_SEND_STATE
	unsigned int events;
#endif

	KUNIT_ASSERT_EQ(test, 0, udp_send_open_loopback(test));
	udp_send_receiver(test, &address);
	ret = udp_send_run(&address, UDP_SEND_MODE_FLUSH, &stage);
	KUNIT_EXPECT_EQ(test, 3, stage);
	KUNIT_ASSERT_EQ(test, sizeof(UDP_SEND_PAYLOAD), ret);
#ifdef CONFIG_RUST_UDP_SEND_STATE
	events = udp_send_event(RUST_UDP_SEND_EVENT_FLUSH);
	KUNIT_EXPECT_GE(test, events, 1);
#endif
}

static void udp_send_splice(struct kunit *test)
{
	struct sockaddr_in address;
	int ret;
	int stage;
#ifdef CONFIG_RUST_UDP_SEND_STATE
	unsigned int events;
#endif

	KUNIT_ASSERT_EQ(test, 0, udp_send_open_loopback(test));
	udp_send_receiver(test, &address);
	ret = udp_send_run(&address, UDP_SEND_MODE_SPLICE, &stage);
	KUNIT_EXPECT_EQ(test, 3, stage);
	KUNIT_ASSERT_EQ(test, sizeof(UDP_SEND_PAYLOAD), ret);
#ifdef CONFIG_RUST_UDP_SEND_STATE
	events = udp_send_event(RUST_UDP_SEND_EVENT_SPLICE);
	KUNIT_EXPECT_GE(test, events, 1);
#endif
}

static struct sk_buff *udp_send_test_skb(void)
{
	struct sk_buff *skb;

	skb = alloc_skb(64, GFP_KERNEL);
	if (!skb)
		return NULL;
	skb_reserve(skb, 16);
	skb_reset_network_header(skb);
	skb_put(skb, sizeof(struct iphdr));
	skb_set_transport_header(skb, sizeof(struct iphdr));
	memset(skb_put(skb, sizeof(struct udphdr) + 16), 0,
	       sizeof(struct udphdr) + 16);
	return skb;
}

static void udp_send_hwcsum(struct kunit *test)
{
	struct sk_buff *skb;
	struct udphdr *uh;
	__be32 src = htonl(0x7f000001);
	__be32 dst = htonl(0x7f000001);
	u16 expected_check;
	int len;

	skb = udp_send_test_skb();
	KUNIT_ASSERT_NOT_NULL(test, skb);
	uh = udp_hdr(skb);
	len = skb->len - skb_transport_offset(skb);
	udp4_hwcsum(skb, src, dst);
	KUNIT_EXPECT_EQ(test, offsetof(struct udphdr, check), skb->csum_offset);
	KUNIT_EXPECT_EQ(test, (int)(skb_transport_header(skb) - skb->head),
			(int)skb->csum_start);
	expected_check = (u16)~csum_tcpudp_magic(src, dst, len, IPPROTO_UDP, 0);
	KUNIT_EXPECT_EQ(test, expected_check, uh->check);
	kfree_skb(skb);
}

static void udp_send_set_csum(struct kunit *test)
{
	struct sk_buff *skb;
	struct udphdr *uh;
	__be32 src = htonl(0x7f000001);
	__be32 dst = htonl(0x7f000001);
	int len;

	skb = udp_send_test_skb();
	KUNIT_ASSERT_NOT_NULL(test, skb);
	uh = udp_hdr(skb);
	len = skb->len - skb_transport_offset(skb);
	udp_set_csum(true, skb, src, dst, len);
	KUNIT_EXPECT_EQ(test, 0, uh->check);
	kfree_skb(skb);

	skb = udp_send_test_skb();
	KUNIT_ASSERT_NOT_NULL(test, skb);
	uh = udp_hdr(skb);
	udp_set_csum(false, skb, src, dst, len);
	KUNIT_EXPECT_EQ(test, CHECKSUM_PARTIAL, (int)skb->ip_summed);
	KUNIT_EXPECT_EQ(test, offsetof(struct udphdr, check), skb->csum_offset);
	KUNIT_EXPECT_EQ(test, (uint16_t)~(udp_v4_check(len, src, dst, 0)),
			uh->check);
	kfree_skb(skb);
}

static int udp_send_worker(void *data)
{
	struct udp_send_worker *worker = data;
	struct socket *socket;
	unsigned int iteration;

	if (sock_create_kern(&init_net, AF_INET, SOCK_DGRAM, IPPROTO_UDP,
			     &socket)) {
		worker->errors++;
		complete(&worker->done);
		return 0;
	}
	WRITE_ONCE(socket->sk->sk_sndbuf, 64 * 1024);
	WRITE_ONCE(socket->sk->sk_rcvbuf, 64 * 1024);
	WRITE_ONCE(socket->sk->sk_sndtimeo, MAX_SCHEDULE_TIMEOUT);
	WRITE_ONCE(socket->sk->sk_rcvtimeo, MAX_SCHEDULE_TIMEOUT);
	if (kernel_connect(socket,
			   (struct sockaddr_unsized *)&worker->destination,
			   sizeof(worker->destination), 0))
		worker->errors++;

	for (iteration = 0; iteration < UDP_SEND_ITERATIONS; iteration++) {
		if (udp_send_message(socket, UDP_SEND_PAYLOAD,
				     sizeof(UDP_SEND_PAYLOAD),
				     0) != sizeof(UDP_SEND_PAYLOAD))
			worker->errors++;
		cond_resched();
	}
	sock_release(socket);
	complete(&worker->done);
	return 0;
}

static void udp_send_concurrent(struct kunit *test)
{
	struct udp_send_worker workers[UDP_SEND_WORKERS] = {};
	struct task_struct *tasks[UDP_SEND_WORKERS] = {};
	struct sockaddr_in address;
	struct socket *receiver;
	bool timed_out = false;
	unsigned int index;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, udp_send_open_loopback(test));
	receiver = udp_send_receiver(test, &address);
	KUNIT_EXPECT_NOT_NULL(test, receiver);
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		workers[index].destination = address;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(udp_send_worker, &workers[index],
					   "udp-send-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 UDP_SEND_TIMEOUT_MS * HZ /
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

#ifdef CONFIG_RUST_UDP_SEND_STATE
static void udp_send_native_failure(struct kunit *test)
{
	struct sockaddr_in address;
	struct socket *receiver;
	unsigned int events;
	int ret;
	int stage;

	KUNIT_ASSERT_EQ(test, 0, udp_send_open_loopback(test));
	receiver = udp_send_receiver(test, &address);
	KUNIT_EXPECT_NOT_NULL(test, receiver);
	rust_udp_send_test_reset();
	ret = udp_send_run(&address, UDP_SEND_MODE_FAILURE, &stage);
	KUNIT_EXPECT_EQ(test, 3, stage);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_EQ(test, 1, rust_udp_send_test_failure_count());
	events = udp_send_event(RUST_UDP_SEND_EVENT_FAILURE);
	KUNIT_EXPECT_EQ(test, 1, events);
	rust_udp_send_test_reset();
}
#endif

static struct kunit_case udp_send_test_cases[] = {
	KUNIT_CASE(udp_send_loopback),
	KUNIT_CASE(udp_send_cork),
	KUNIT_CASE(udp_send_flush),
	KUNIT_CASE(udp_send_splice),
	KUNIT_CASE(udp_send_hwcsum),
	KUNIT_CASE(udp_send_set_csum),
	KUNIT_CASE(udp_send_concurrent),
#ifdef CONFIG_RUST_UDP_SEND_STATE
	KUNIT_CASE(udp_send_native_failure),
#endif
	{}
};

static struct kunit_suite udp_send_test_suite = {
	.name = "udp_send_state",
	.test_cases = udp_send_test_cases,
};

kunit_test_suite(udp_send_test_suite);
