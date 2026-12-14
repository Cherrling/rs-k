// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/err.h>
#include <linux/jiffies.h>
#include <linux/kernel.h>
#include <linux/kthread.h>
#include <linux/net.h>
#include <linux/netlink-message-state-rust.h>
#include <linux/netlink.h>
#include <linux/sched.h>
#include <linux/skbuff.h>
#include <linux/string.h>
#include <net/net_namespace.h>
#include <net/netlink.h>
#include <net/sock.h>

#define NETLINK_MESSAGE_TEST_WORKERS 4
#define NETLINK_MESSAGE_TEST_ITERATIONS 128
#define TEST_WAIT (5 * HZ)
#define NETLINK_MESSAGE_TEST_ALLOC_SIZE 256

enum netlink_message_test_stage {
	TEST_STAGE_PUT = RUST_NETLINK_MESSAGE_TEST_PUT,
	TEST_STAGE_ACK = RUST_NETLINK_MESSAGE_TEST_ACK,
	TEST_STAGE_RECEIVE = RUST_NETLINK_MESSAGE_TEST_RECEIVE,
	TEST_STAGE_NOTIFY = RUST_NETLINK_MESSAGE_TEST_NOTIFY,
	TEST_FAIL_ACK_ROLLBACK = RUST_NETLINK_MESSAGE_TEST_FAIL_ACK_ROLLBACK,
};

static atomic_t receive_calls;
static int receive_result;
static atomic_t workers_done;
static atomic_t workers_errors;
static struct completion workers_complete;

static int netlink_message_test_receive(struct sk_buff *skb,
					struct nlmsghdr *nlh,
					struct netlink_ext_ack *extack)
{
	atomic_inc(&receive_calls);
	return receive_result;
}

static int netlink_message_test_socket(struct socket **sock, u32 *portid)
{
	struct sockaddr_nl address = {
		.nl_family = AF_NETLINK,
	};
	int error;

	error = sock_create_kern(&init_net, AF_NETLINK, SOCK_RAW,
				 NETLINK_USERSOCK, sock);
	if (error)
		return error;

	error = kernel_bind(*sock, (struct sockaddr_unsized *)&address,
			    sizeof(address));
	if (error) {
		sock_release(*sock);
		*sock = NULL;
		return error;
	}

	*portid = rust_netlink_message_test_socket_portid(*sock);
	return 0;
}

static struct sk_buff *netlink_message_test_skb(u32 portid, u32 seq, u16 type,
						u16 flags, int payload)
{
	struct sk_buff *skb;
	struct nlmsghdr *nlh;

	skb = alloc_skb(NETLINK_MESSAGE_TEST_ALLOC_SIZE, GFP_KERNEL);
	if (!skb)
		return NULL;

	nlh = __nlmsg_put(skb, portid, seq, type, payload, flags);
	if (!nlh) {
		kfree_skb(skb);
		return NULL;
	}
	memset(nlmsg_data(nlh), 0x5a, payload);
	return skb;
}

static u32 netlink_message_test_count(u32 stage)
{
	return rust_netlink_message_test_count(stage);
}

static void netlink_message_test_put(struct kunit *test)
{
	struct sk_buff *skb;
	struct nlmsghdr *nlh;
	u8 *padding;

	skb = alloc_skb(NETLINK_MESSAGE_TEST_ALLOC_SIZE, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, skb);

	nlh = __nlmsg_put(skb, 0x11223344, 0x55667788, 0x1234, 9, 0x42);
	KUNIT_ASSERT_NOT_NULL(test, nlh);
	KUNIT_EXPECT_PTR_EQ(test, nlh, (struct nlmsghdr *)skb->data);
	KUNIT_EXPECT_EQ(test, 0x1234, nlh->nlmsg_type);
	KUNIT_EXPECT_EQ(test, NLMSG_HDRLEN + 9, nlh->nlmsg_len);
	KUNIT_EXPECT_EQ(test, 0x42, nlh->nlmsg_flags);
	KUNIT_EXPECT_EQ(test, 0x11223344, nlh->nlmsg_pid);
	KUNIT_EXPECT_EQ(test, 0x55667788, nlh->nlmsg_seq);
	KUNIT_EXPECT_EQ(test, NLMSG_ALIGN(nlh->nlmsg_len), skb->len);
	padding = (u8 *)nlh + nlh->nlmsg_len;
	KUNIT_EXPECT_EQ(test, 0, padding[0]);
	KUNIT_EXPECT_EQ(test, 0, padding[1]);
	KUNIT_EXPECT_EQ(test, 0, padding[2]);

	kfree_skb(skb);
}

static void netlink_message_test_receive_validation(struct kunit *test)
{
	struct sk_buff *skb;
	struct nlmsghdr *nlh;

	atomic_set(&receive_calls, 0);
	receive_result = 0;

	skb = netlink_message_test_skb(1, 2, 0x20, NLM_F_REQUEST, 8);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_EXPECT_EQ(test, 0,
			netlink_rcv_skb(skb, netlink_message_test_receive));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&receive_calls));
	KUNIT_EXPECT_EQ(test, 0, skb->len);
	kfree_skb(skb);

	skb = netlink_message_test_skb(1, 3, 0x20, NLM_F_REQUEST, 4);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	nlh = nlmsg_hdr(skb);
	nlh->nlmsg_len = NLMSG_HDRLEN - 1;
	KUNIT_EXPECT_EQ(test, 0,
			netlink_rcv_skb(skb, netlink_message_test_receive));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&receive_calls));
	KUNIT_EXPECT_EQ(test, NLMSG_HDRLEN + 4, skb->len);
	kfree_skb(skb);

	skb = netlink_message_test_skb(1, 4, 0x20, 0, 4);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_EXPECT_EQ(test, 0,
			netlink_rcv_skb(skb, netlink_message_test_receive));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&receive_calls));
	KUNIT_EXPECT_EQ(test, 0, skb->len);
	kfree_skb(skb);

	skb = netlink_message_test_skb(1, 5, NLMSG_NOOP, NLM_F_REQUEST, 4);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_EXPECT_EQ(test, 0,
			netlink_rcv_skb(skb, netlink_message_test_receive));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&receive_calls));
	KUNIT_EXPECT_EQ(test, 0, skb->len);
	kfree_skb(skb);

	skb = netlink_message_test_skb(1, 6, 0x20, NLM_F_REQUEST | NLM_F_ACK,
				       4);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	receive_result = -EINTR;
	KUNIT_EXPECT_EQ(test, 0,
			netlink_rcv_skb(skb, netlink_message_test_receive));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&receive_calls));
	KUNIT_EXPECT_EQ(test, 0, skb->len);
	kfree_skb(skb);
}

static struct sk_buff *netlink_message_test_receive_ack(struct socket *sock,
							struct kunit *test)
{
	int error = 0;
	struct sk_buff *skb;

	skb = skb_recv_datagram(sock->sk, MSG_DONTWAIT, &error);
	KUNIT_EXPECT_EQ(test, 0, error);
	return skb;
}

static void netlink_message_test_ack(struct kunit *test)
{
	static const u8 payload[8] = { 1, 2, 3, 4, 5, 6, 7, 8 };
	struct socket *source = NULL;
	struct socket *dest = NULL;
	struct netlink_ext_ack extack = {
		._msg = "bad request",
		.cookie = { 1, 2, 3, 4, 5, 6, 7, 8 },
		.cookie_len = 8,
	};
	struct sk_buff *input;
	struct sk_buff *ack;
	struct nlmsgerr *errmsg;
	struct nlmsghdr *nlh;
	u32 source_portid;
	u32 dest_portid;
	int error;

	error = netlink_message_test_socket(&source, &source_portid);
	KUNIT_ASSERT_EQ(test, 0, error);
	error = netlink_message_test_socket(&dest, &dest_portid);
	KUNIT_ASSERT_EQ(test, 0, error);

	rust_netlink_message_test_set_ext_ack(source, true);
	rust_netlink_message_test_set_cap_ack(source, false);

	input = netlink_message_test_skb(source_portid, 77, 0x20, NLM_F_REQUEST,
					 sizeof(payload));
	KUNIT_ASSERT_NOT_NULL(test, input);
	nlh = nlmsg_hdr(input);
	memcpy(nlmsg_data(nlh), payload, sizeof(payload));
	rust_netlink_message_test_set_input(input, source, dest_portid);

	netlink_ack(input, nlh, -EINVAL, &extack);
	ack = netlink_message_test_receive_ack(dest, test);
	KUNIT_ASSERT_NOT_NULL(test, ack);
	nlh = nlmsg_hdr(ack);
	errmsg = nlmsg_data(nlh);
	KUNIT_EXPECT_EQ(test, -EINVAL, errmsg->error);
	KUNIT_EXPECT_EQ(test, 77, errmsg->msg.nlmsg_seq);
	KUNIT_EXPECT_EQ(test, 0, nlh->nlmsg_flags & NLM_F_CAPPED);
	KUNIT_EXPECT_NE(test, 0, nlh->nlmsg_flags & NLM_F_ACK_TLVS);
	KUNIT_EXPECT_GE(test, nlh->nlmsg_len,
			NLMSG_HDRLEN + sizeof(*errmsg) + sizeof(payload));
	KUNIT_EXPECT_MEMEQ(test, (u8 *)errmsg + sizeof(*errmsg), payload,
			   sizeof(payload));
	skb_free_datagram(dest->sk, ack);
	kfree_skb(input);

	rust_netlink_message_test_set_ext_ack(source, false);
	rust_netlink_message_test_set_cap_ack(source, true);
	input = netlink_message_test_skb(source_portid, 78, 0x20, NLM_F_REQUEST,
					 sizeof(payload));
	KUNIT_ASSERT_NOT_NULL(test, input);
	nlh = nlmsg_hdr(input);
	rust_netlink_message_test_set_input(input, source, dest_portid);
	netlink_ack(input, nlh, -EINVAL, NULL);
	ack = netlink_message_test_receive_ack(dest, test);
	KUNIT_ASSERT_NOT_NULL(test, ack);
	nlh = nlmsg_hdr(ack);
	KUNIT_EXPECT_NE(test, 0, nlh->nlmsg_flags & NLM_F_CAPPED);
	KUNIT_EXPECT_EQ(test, NLMSG_HDRLEN + sizeof(*errmsg), nlh->nlmsg_len);
	skb_free_datagram(dest->sk, ack);
	kfree_skb(input);

	sock_release(dest);
	sock_release(source);
}

static void netlink_message_test_notify(struct kunit *test)
{
	struct socket *source = NULL;
	struct socket *dest = NULL;
	struct sk_buff *skb;
	struct sk_buff *received;
	u32 source_portid;
	u32 dest_portid;
	int error;

	error = netlink_message_test_socket(&source, &source_portid);
	KUNIT_ASSERT_EQ(test, 0, error);
	error = netlink_message_test_socket(&dest, &dest_portid);
	KUNIT_ASSERT_EQ(test, 0, error);

	skb = netlink_message_test_skb(source_portid, 91, 0x20, 0, 8);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_EXPECT_EQ(test, 0,
			nlmsg_notify(source->sk, skb, dest_portid, 0, 1,
				     GFP_KERNEL));
	received = netlink_message_test_receive_ack(dest, test);
	KUNIT_ASSERT_NOT_NULL(test, received);
	KUNIT_EXPECT_EQ(test, 91, nlmsg_hdr(received)->nlmsg_seq);
	skb_free_datagram(dest->sk, received);

	skb = netlink_message_test_skb(source_portid, 92, 0x20, 0, 8);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_EXPECT_EQ(test, 0,
			nlmsg_notify(source->sk, skb, dest_portid, 0, 0,
				     GFP_KERNEL));
	KUNIT_EXPECT_EQ(test, NLMSG_HDRLEN + 8, skb->len);
	kfree_skb(skb);

	sock_release(dest);
	sock_release(source);
}

static void netlink_message_test_failure_stages(struct kunit *test)
{
	struct socket *source = NULL;
	struct socket *dest = NULL;
	struct sk_buff *input;
	struct sk_buff *empty;
	struct sk_buff *unexpected;
	struct nlmsghdr *nlh;
	u32 source_portid;
	u32 dest_portid;
	u32 stage;
	int error;

	error = netlink_message_test_socket(&source, &source_portid);
	KUNIT_ASSERT_EQ(test, 0, error);
	error = netlink_message_test_socket(&dest, &dest_portid);
	KUNIT_ASSERT_EQ(test, 0, error);

	rust_netlink_message_test_reset();
	input = netlink_message_test_skb(source_portid, 100, 0x20,
					 NLM_F_REQUEST, 4);
	KUNIT_ASSERT_NOT_NULL(test, input);
	nlh = nlmsg_hdr(input);
	rust_netlink_message_test_set_input(input, source, dest_portid);

	empty = alloc_skb(0, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, empty);
	KUNIT_EXPECT_EQ(test, 0,
			netlink_rcv_skb(empty, netlink_message_test_receive));
	kfree_skb(empty);
	KUNIT_EXPECT_EQ(test, 0,
			nlmsg_notify(source->sk, input, dest_portid, 0, 0,
				     GFP_KERNEL));
	rust_netlink_message_test_fail_next(TEST_STAGE_ACK);
	netlink_ack(input, nlh, -EINVAL, NULL);
	KUNIT_EXPECT_EQ(test, ENOBUFS, READ_ONCE(source->sk->sk_err));
	KUNIT_EXPECT_EQ(test, 1, rust_netlink_message_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1, netlink_message_test_count(TEST_STAGE_PUT));
	KUNIT_EXPECT_EQ(test, 1, netlink_message_test_count(TEST_STAGE_ACK));
	KUNIT_EXPECT_EQ(test, 1,
			netlink_message_test_count(TEST_STAGE_RECEIVE));
	KUNIT_EXPECT_EQ(test, 1, netlink_message_test_count(TEST_STAGE_NOTIFY));

	error = 0;
	unexpected = skb_recv_datagram(dest->sk, MSG_DONTWAIT, &error);
	KUNIT_EXPECT_PTR_EQ(test, NULL, unexpected);
	WRITE_ONCE(source->sk->sk_err, 0);

	rust_netlink_message_test_reset();
	rust_netlink_message_test_fail_next(TEST_FAIL_ACK_ROLLBACK);
	netlink_ack(input, nlh, -EINVAL, NULL);
	KUNIT_EXPECT_EQ(test, ENOBUFS, READ_ONCE(source->sk->sk_err));
	KUNIT_EXPECT_EQ(test, 1, rust_netlink_message_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0,
			netlink_message_test_count(TEST_STAGE_RECEIVE));
	KUNIT_EXPECT_EQ(test, 0, netlink_message_test_count(TEST_STAGE_PUT));
	KUNIT_EXPECT_EQ(test, 1, netlink_message_test_count(TEST_STAGE_ACK));
	error = 0;
	unexpected = skb_recv_datagram(dest->sk, MSG_DONTWAIT, &error);
	KUNIT_EXPECT_PTR_EQ(test, NULL, unexpected);

	for (stage = 0; stage < RUST_NETLINK_MESSAGE_TEST_STAGE_COUNT; stage++)
		KUNIT_EXPECT_TRUE(test, rust_netlink_message_test_stage(stage));
	KUNIT_EXPECT_EQ(test, 0, rust_netlink_message_test_count(U32_MAX));
	KUNIT_EXPECT_FALSE(test, rust_netlink_message_test_stage(U32_MAX));

	kfree_skb(input);
	sock_release(dest);
	sock_release(source);
}

static int netlink_message_test_worker(void *data)
{
	int iteration;

	for (iteration = 0; iteration < NETLINK_MESSAGE_TEST_ITERATIONS;
	     iteration++) {
		struct sk_buff *skb = alloc_skb(64, GFP_KERNEL);

		if (!skb || !__nlmsg_put(skb, 0, iteration, 0x20, 8, 0)) {
			atomic_inc(&workers_errors);
			kfree_skb(skb);
			break;
		}
		kfree_skb(skb);
	}

	atomic_inc(&workers_done);
	complete(&workers_complete);
	return 0;
}

static void netlink_message_test_stop_workers(struct task_struct **tasks)
{
	int index;

	for (index = 0; index < NETLINK_MESSAGE_TEST_WORKERS; index++) {
		if (!IS_ERR_OR_NULL(tasks[index]))
			kthread_stop(tasks[index]);
	}
}

static void netlink_message_test_concurrent(struct kunit *test)
{
	struct task_struct *tasks[NETLINK_MESSAGE_TEST_WORKERS] = {};
	unsigned long ok;
	int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	atomic_set(&workers_done, 0);
	atomic_set(&workers_errors, 0);
	init_completion(&workers_complete);

	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		tasks[index] = kthread_run(netlink_message_test_worker, NULL,
					   "netlink-msg-%d", index);
		if (IS_ERR(tasks[index])) {
			KUNIT_FAIL(test, "failed to start worker %d", index);
			tasks[index] = NULL;
			goto out_stop;
		}
	}
	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		ok = wait_for_completion_timeout(&workers_complete, TEST_WAIT);
		if (!ok) {
			KUNIT_FAIL(test, "worker completion timed out");
			goto out_stop;
		}
	}

	KUNIT_EXPECT_EQ(test, NETLINK_MESSAGE_TEST_WORKERS,
			atomic_read(&workers_done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers_errors));

out_stop:
	netlink_message_test_stop_workers(tasks);
}

static struct kunit_case netlink_message_state_test_cases[] = {
	KUNIT_CASE(netlink_message_test_put),
	KUNIT_CASE(netlink_message_test_receive_validation),
	KUNIT_CASE(netlink_message_test_ack),
	KUNIT_CASE(netlink_message_test_notify),
	KUNIT_CASE(netlink_message_test_failure_stages),
	KUNIT_CASE(netlink_message_test_concurrent),
	{}
};

static struct kunit_suite netlink_message_state_test_suite = {
	.name = "netlink-message-state",
	.test_cases = netlink_message_state_test_cases,
};

kunit_test_suite(netlink_message_state_test_suite);
