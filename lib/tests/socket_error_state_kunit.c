// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cred.h>
#include <linux/errno.h>
#include <linux/errqueue.h>
#include <linux/gfp.h>
#include <linux/in.h>
#include <linux/kthread.h>
#include <linux/skbuff.h>
#include <linux/socket-error-state-rust.h>
#include <linux/types.h>
#include <linux/uio.h>
#include <net/sock.h>

#define SOCKET_ERROR_TEST_WORKERS 4
#define SOCKET_ERROR_TEST_ROUNDS 64
#define SOCKET_ERROR_TEST_TIMEOUT (5 * HZ)

struct socket_error_test_fixture {
	struct proto proto;
	struct sock *sk;
	atomic_t report_calls;
};

static atomic_t socket_error_test_skb_destructor_calls;

static void socket_error_test_skb_destructor(struct sk_buff *skb)
{
	(void)skb;
	atomic_inc(&socket_error_test_skb_destructor_calls);
}

static void socket_error_test_sk_error_report(struct sock *sk)
{
	struct socket_error_test_fixture *fixture = sk->sk_user_data;

	atomic_inc(&fixture->report_calls);
}

static void socket_error_test_fixture_destroy(void *data)
{
	struct socket_error_test_fixture *fixture = data;
	struct sk_buff *skb;

	while ((skb = skb_dequeue(&fixture->sk->sk_error_queue)))
		kfree_skb(skb);
	sock_put(fixture->sk);
}

static noinline_for_stack struct socket_error_test_fixture *
socket_error_test_fixture_new(struct kunit *test)
{
	struct socket_error_test_fixture *fixture;
	int ret;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	if (!fixture)
		return NULL;

	fixture->proto.obj_size = sizeof(struct sock);
	fixture->sk =
		sk_alloc(&init_net, AF_UNIX, GFP_KERNEL, &fixture->proto, 1);
	if (!fixture->sk)
		return NULL;

	sock_init_data_uid(NULL, fixture->sk, KUIDT_INIT(0));
	fixture->sk->sk_type = SOCK_DGRAM;
	fixture->sk->sk_rcvbuf = 1 << 20;
	fixture->sk->sk_user_data = fixture;
	fixture->sk->sk_error_report = socket_error_test_sk_error_report;
	atomic_set(&fixture->report_calls, 0);

	ret = kunit_add_action_or_reset(test, socket_error_test_fixture_destroy,
					fixture);
	if (ret)
		return NULL;
	return fixture;
}

static noinline_for_stack struct sk_buff *
socket_error_test_skb(struct kunit *test, int length, unsigned char value,
		      unsigned int origin, unsigned int error_number)
{
	struct sk_buff *skb = alloc_skb(length + 64, GFP_KERNEL);
	struct sock_exterr_skb *serr;

	KUNIT_ASSERT_NOT_NULL(test, skb);
	if (length)
		memset(skb_put(skb, length), value, length);
	memset(skb->cb, 0, sizeof(skb->cb));
	serr = SKB_EXT_ERR(skb);
	serr->ee.ee_origin = origin;
	serr->ee.ee_errno = error_number;
	return skb;
}

static noinline_for_stack void
socket_error_test_message(struct msghdr *msg, struct kvec *iov, void *data,
			  size_t data_length, void *control,
			  size_t control_length)
{
	memset(msg, 0, sizeof(*msg));
	iov->iov_base = data;
	iov->iov_len = data_length;
	iov_iter_kvec(&msg->msg_iter, ITER_DEST, iov, 1, data_length);
	msg->msg_control = control;
	msg->msg_controllen = control_length;
}

static noinline_for_stack void
socket_error_test_collect_clear(struct kunit *test)
{
	struct socket_error_test_fixture *fixture =
		socket_error_test_fixture_new(test);
	struct sock *sk;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = fixture->sk;

	KUNIT_EXPECT_EQ(test, 0, sock_error(sk));
	WRITE_ONCE(sk->sk_err, ECONNREFUSED);
	WRITE_ONCE(sk->sk_err_soft, EIO);
	KUNIT_EXPECT_EQ(test, -ECONNREFUSED, sock_error(sk));
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(sk->sk_err));
	KUNIT_EXPECT_EQ(test, EIO, READ_ONCE(sk->sk_err_soft));
	KUNIT_EXPECT_EQ(test, 0, sock_error(sk));
	KUNIT_EXPECT_EQ(test, EIO, READ_ONCE(sk->sk_err_soft));

	WRITE_ONCE(sk->sk_err, EAGAIN);
	KUNIT_EXPECT_EQ(test, -EAGAIN, sock_error(sk));
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(sk->sk_err));
}

static noinline_for_stack void
socket_error_test_report_callback(struct kunit *test)
{
	struct socket_error_test_fixture *fixture =
		socket_error_test_fixture_new(test);
	struct sock *sk;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = fixture->sk;

	sk->sk_family = AF_UNIX;
	sk_error_report(sk);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fixture->report_calls));

	sk->sk_family = AF_INET;
	sk_error_report(sk);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&fixture->report_calls));

	sk->sk_family = AF_INET6;
	sk_error_report(sk);
	KUNIT_EXPECT_EQ(test, 3, atomic_read(&fixture->report_calls));

	sk->sk_family = AF_UNSPEC;
	sk_error_report(sk);
	KUNIT_EXPECT_EQ(test, 4, atomic_read(&fixture->report_calls));
}

static noinline_for_stack void
socket_error_test_queue_success(struct kunit *test)
{
	struct socket_error_test_fixture *fixture =
		socket_error_test_fixture_new(test);
	struct sock *sk;
	struct sk_buff *skb, *queued;
	unsigned int truesize;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = fixture->sk;
	atomic_set(&socket_error_test_skb_destructor_calls, 0);
	skb = socket_error_test_skb(test, 48, 0x5a, SO_EE_ORIGIN_LOCAL, EIO);
	truesize = skb->truesize;
	skb->destructor = socket_error_test_skb_destructor;

	KUNIT_EXPECT_EQ(test, 0, sock_queue_err_skb(sk, skb));
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&socket_error_test_skb_destructor_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fixture->report_calls));
	KUNIT_EXPECT_EQ(test, 1U, skb_queue_len(&sk->sk_error_queue));
	KUNIT_EXPECT_PTR_EQ(test, skb, skb_peek(&sk->sk_error_queue));
	KUNIT_EXPECT_PTR_EQ(test, skb, skb_peek_tail(&sk->sk_error_queue));
	KUNIT_EXPECT_PTR_EQ(test, sk, skb->sk);
	KUNIT_EXPECT_TRUE(test, skb->destructor == sock_rmem_free);
	KUNIT_EXPECT_EQ(test, (int)truesize, atomic_read(&sk->sk_rmem_alloc));
	KUNIT_EXPECT_EQ(test, (unsigned int)PACKET_OUTGOING,
			(unsigned int)skb->pkt_type);

	queued = skb_dequeue(&sk->sk_error_queue);
	KUNIT_EXPECT_PTR_EQ(test, skb, queued);
	kfree_skb(queued);
	KUNIT_EXPECT_EQ(test, 0U, skb_queue_len(&sk->sk_error_queue));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&sk->sk_rmem_alloc));
}

static noinline_for_stack void
socket_error_test_queue_rejection(struct kunit *test)
{
	struct socket_error_test_fixture *fixture =
		socket_error_test_fixture_new(test);
	struct sock *sk;
	struct sk_buff *skb, *queued;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = fixture->sk;
	atomic_set(&socket_error_test_skb_destructor_calls, 0);
	skb = socket_error_test_skb(test, 32, 0x5a, SO_EE_ORIGIN_LOCAL, EIO);
	skb->destructor = socket_error_test_skb_destructor;
	WRITE_ONCE(sk->sk_rcvbuf, skb->truesize);

	KUNIT_EXPECT_EQ(test, -ENOMEM, sock_queue_err_skb(sk, skb));
	KUNIT_EXPECT_EQ(test, 0U, skb_queue_len(&sk->sk_error_queue));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&sk->sk_rmem_alloc));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&fixture->report_calls));
	KUNIT_EXPECT_EQ(test, 0,
			atomic_read(&socket_error_test_skb_destructor_calls));
	KUNIT_EXPECT_NULL(test, skb->sk);
	kfree_skb(skb);

	WRITE_ONCE(sk->sk_rcvbuf, 1 << 20);
	sock_set_flag(sk, SOCK_DEAD);
	skb = socket_error_test_skb(test, 32, 0x5a, SO_EE_ORIGIN_LOCAL, EIO);
	KUNIT_EXPECT_EQ(test, 0, sock_queue_err_skb(sk, skb));
	KUNIT_EXPECT_EQ(test, 1U, skb_queue_len(&sk->sk_error_queue));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&fixture->report_calls));

	queued = skb_dequeue(&sk->sk_error_queue);
	KUNIT_EXPECT_PTR_EQ(test, skb, queued);
	kfree_skb(queued);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&sk->sk_rmem_alloc));
}

static noinline_for_stack void
socket_error_test_dequeue_reconcile(struct kunit *test)
{
	struct socket_error_test_fixture *fixture =
		socket_error_test_fixture_new(test);
	struct sock *sk;
	struct sk_buff *first, *second, *third, *skb;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = fixture->sk;
	first = socket_error_test_skb(test, 24, 0x51, SO_EE_ORIGIN_ICMP,
				      ECONNREFUSED);
	second = socket_error_test_skb(test, 24, 0x52, SO_EE_ORIGIN_ICMP6,
				       EHOSTUNREACH);
	third = socket_error_test_skb(test, 24, 0x53, SO_EE_ORIGIN_LOCAL, EIO);

	KUNIT_EXPECT_EQ(test, 0, sock_queue_err_skb(sk, first));
	KUNIT_EXPECT_EQ(test, 0, sock_queue_err_skb(sk, second));
	KUNIT_EXPECT_EQ(test, 0, sock_queue_err_skb(sk, third));
	atomic_set(&fixture->report_calls, 0);

	skb = sock_dequeue_err_skb(sk);
	KUNIT_EXPECT_PTR_EQ(test, first, skb);
	KUNIT_EXPECT_EQ(test, EHOSTUNREACH, READ_ONCE(sk->sk_err));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fixture->report_calls));
	KUNIT_EXPECT_EQ(test, 2U, skb_queue_len(&sk->sk_error_queue));
	kfree_skb(skb);

	skb = sock_dequeue_err_skb(sk);
	KUNIT_EXPECT_PTR_EQ(test, second, skb);
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(sk->sk_err));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&fixture->report_calls));
	KUNIT_EXPECT_EQ(test, 1U, skb_queue_len(&sk->sk_error_queue));
	kfree_skb(skb);

	WRITE_ONCE(sk->sk_err, EIO);
	skb = sock_dequeue_err_skb(sk);
	KUNIT_EXPECT_PTR_EQ(test, third, skb);
	KUNIT_EXPECT_EQ(test, EIO, READ_ONCE(sk->sk_err));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&fixture->report_calls));
	KUNIT_EXPECT_TRUE(test, skb_queue_empty(&sk->sk_error_queue));
	kfree_skb(skb);

	KUNIT_EXPECT_NULL(test, sock_dequeue_err_skb(sk));
	KUNIT_EXPECT_EQ(test, EIO, READ_ONCE(sk->sk_err));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&fixture->report_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&sk->sk_rmem_alloc));
}

static noinline_for_stack void
socket_error_test_recv_success(struct kunit *test)
{
	unsigned char control[CMSG_SPACE(sizeof(struct sock_extended_err))];
	struct socket_error_test_fixture *fixture =
		socket_error_test_fixture_new(test);
	struct sock_extended_err *observed_extended;
	struct sock_extended_err expected = {};
	unsigned char data[64] = {};
	struct sock_extended_err *extended;
	struct sk_buff *skb;
	struct msghdr cmsg_msg = {};
	struct cmsghdr *cmsg;
	struct msghdr msg;
	struct kvec iov;
	struct sock *sk;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = fixture->sk;
	skb = socket_error_test_skb(test, 48, 0x5a, SO_EE_ORIGIN_LOCAL, EIO);
	extended = &SKB_EXT_ERR(skb)->ee;
	extended->ee_info = 0x1234;
	extended->ee_data = 0x5678;
	expected = *extended;
	KUNIT_ASSERT_EQ(test, 0, sock_queue_err_skb(sk, skb));
	memset(control, 0, sizeof(control));
	socket_error_test_message(&msg, &iov, data, sizeof(data), control,
				  sizeof(control));

	KUNIT_EXPECT_EQ(test, 48,
			sock_recv_errqueue(sk, &msg, 64, SOL_IP, IP_RECVERR));
	KUNIT_EXPECT_EQ(test, 16, msg.msg_iter.count);
	KUNIT_EXPECT_TRUE(test, msg.msg_flags & MSG_ERRQUEUE);
	KUNIT_EXPECT_FALSE(test, msg.msg_flags & MSG_TRUNC);
	KUNIT_EXPECT_MEMEQ(test, data, "\x5a\x5a\x5a\x5a\x5a\x5a\x5a\x5a", 8);
	cmsg_msg.msg_control = control;
	cmsg_msg.msg_controllen = sizeof(control);
	cmsg = CMSG_FIRSTHDR(&cmsg_msg);
	KUNIT_ASSERT_NOT_NULL(test, cmsg);
	KUNIT_EXPECT_EQ(test, SOL_IP, cmsg->cmsg_level);
	KUNIT_EXPECT_EQ(test, IP_RECVERR, cmsg->cmsg_type);
	KUNIT_EXPECT_EQ(test, (size_t)CMSG_LEN(sizeof(expected)),
			(size_t)cmsg->cmsg_len);
	observed_extended = (struct sock_extended_err *)CMSG_DATA(cmsg);
	KUNIT_EXPECT_MEMEQ(test, observed_extended, &expected,
			   sizeof(expected));
	KUNIT_EXPECT_NULL(test, CMSG_NXTHDR(&cmsg_msg, cmsg));
	KUNIT_EXPECT_TRUE(test, skb_queue_empty(&sk->sk_error_queue));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&sk->sk_rmem_alloc));
}

static noinline_for_stack void
socket_error_test_recv_truncate(struct kunit *test)
{
	unsigned char control[CMSG_SPACE(sizeof(struct sock_extended_err))];
	struct socket_error_test_fixture *fixture =
		socket_error_test_fixture_new(test);
	unsigned char data[64] = {};
	struct sk_buff *skb;
	struct msghdr cmsg_msg = {};
	struct msghdr msg;
	struct kvec iov;
	struct sock *sk;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = fixture->sk;
	memset(control, 0, sizeof(control));
	socket_error_test_message(&msg, &iov, data, sizeof(data), control,
				  sizeof(control));
	KUNIT_EXPECT_EQ(test, -EAGAIN,
			sock_recv_errqueue(sk, &msg, 32, SOL_IP, IP_RECVERR));
	KUNIT_EXPECT_EQ(test, 0, msg.msg_flags);

	skb = socket_error_test_skb(test, 64, 0x5a, SO_EE_ORIGIN_LOCAL, EIO);
	KUNIT_ASSERT_EQ(test, 0, sock_queue_err_skb(sk, skb));
	memset(data, 0, sizeof(data));
	memset(control, 0, sizeof(control));
	socket_error_test_message(&msg, &iov, data, sizeof(data), control,
				  sizeof(control));

	KUNIT_EXPECT_EQ(test, 32,
			sock_recv_errqueue(sk, &msg, 32, SOL_IP, IP_RECVERR));
	KUNIT_EXPECT_EQ(test, 32, msg.msg_iter.count);
	KUNIT_EXPECT_TRUE(test, msg.msg_flags & MSG_ERRQUEUE);
	KUNIT_EXPECT_TRUE(test, msg.msg_flags & MSG_TRUNC);
	KUNIT_EXPECT_MEMEQ(test, data, "\x5a\x5a\x5a\x5a\x5a\x5a\x5a\x5a", 8);
	cmsg_msg.msg_control = control;
	cmsg_msg.msg_controllen = sizeof(control);
	KUNIT_EXPECT_NOT_NULL(test, CMSG_FIRSTHDR(&cmsg_msg));
	KUNIT_EXPECT_TRUE(test, skb_queue_empty(&sk->sk_error_queue));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&sk->sk_rmem_alloc));
}

static noinline_for_stack void
socket_error_test_recv_copy_failure(struct kunit *test)
{
	unsigned char control[CMSG_SPACE(sizeof(struct sock_extended_err))];
	struct socket_error_test_fixture *fixture =
		socket_error_test_fixture_new(test);
	unsigned char data[16] = {};
	struct sk_buff *skb;
	struct msghdr msg;
	struct kvec iov;
	struct sock *sk;
	int index;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = fixture->sk;
	skb = socket_error_test_skb(test, 64, 0x5a, SO_EE_ORIGIN_LOCAL, EIO);
	KUNIT_ASSERT_EQ(test, 0, sock_queue_err_skb(sk, skb));
	memset(control, 0xcc, sizeof(control));
	socket_error_test_message(&msg, &iov, data, sizeof(data), control,
				  sizeof(control));
	KUNIT_ASSERT_EQ(test, 0,
			import_ubuf(ITER_DEST, (void __user *)0x1000UL,
				    sizeof(data), &msg.msg_iter));

	KUNIT_EXPECT_EQ(test, -EFAULT,
			sock_recv_errqueue(sk, &msg, 64, SOL_IP, IP_RECVERR));
	KUNIT_EXPECT_EQ(test, 0, msg.msg_flags);
	for (index = 0; index < (int)sizeof(control); index++)
		KUNIT_EXPECT_EQ(test, 0xcc, control[index]);
	KUNIT_EXPECT_TRUE(test, skb_queue_empty(&sk->sk_error_queue));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&sk->sk_rmem_alloc));
}

struct socket_error_test_worker {
	struct socket_error_test_fixture *fixture;
	struct completion start;
	struct completion done;
	atomic_t errors;
	int active_errors;
	int dequeued;
};

static int socket_error_test_worker(void *data)
{
	struct socket_error_test_worker *worker = data;
	struct socket_error_test_fixture *fixture = worker->fixture;
	struct sk_buff *skb;
	unsigned int round;

	wait_for_completion(&worker->start);
	for (round = 0; round < SOCKET_ERROR_TEST_ROUNDS; round++) {
		int error = sock_error(fixture->sk);

		if (error != 0) {
			if (error != -ECONNREFUSED)
				atomic_inc(&worker->errors);
			worker->active_errors++;
		}
		skb = sock_dequeue_err_skb(fixture->sk);
		if (skb) {
			worker->dequeued++;
			kfree_skb(skb);
		}
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule_timeout_uninterruptible(1);
	return 0;
}

static noinline_for_stack void socket_error_test_concurrent(struct kunit *test)
{
	struct socket_error_test_worker *workers;
	struct socket_error_test_fixture *fixture =
		socket_error_test_fixture_new(test);
	struct task_struct *tasks[SOCKET_ERROR_TEST_WORKERS];
	struct sk_buff *skb;
	unsigned int index;
	int active_errors = 0;
	int dequeued = 0;
	bool timed_out = false;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	WRITE_ONCE(fixture->sk->sk_err, ECONNREFUSED);
	skb = socket_error_test_skb(test, 16, 0x5a, SO_EE_ORIGIN_LOCAL, EIO);
	KUNIT_ASSERT_EQ(test, 0, sock_queue_err_skb(fixture->sk, skb));
	workers = kunit_kzalloc(
		test, sizeof(*workers) * SOCKET_ERROR_TEST_WORKERS, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	for (index = 0; index < SOCKET_ERROR_TEST_WORKERS; index++) {
		struct socket_error_test_worker *worker = &workers[index];

		worker->fixture = fixture;
		init_completion(&worker->start);
		init_completion(&worker->done);
		atomic_set(&worker->errors, 0);
		tasks[index] = kthread_run(socket_error_test_worker, worker,
					   "socket-err-%u", index);
		if (IS_ERR_OR_NULL(tasks[index]))
			tasks[index] = NULL;
		else
			get_task_struct(tasks[index]);
	}
	for (index = 0; index < SOCKET_ERROR_TEST_WORKERS; index++) {
		struct socket_error_test_worker *worker = &workers[index];

		complete_all(&worker->start);
		if (tasks[index] &&
		    !wait_for_completion_timeout(&worker->done,
						 SOCKET_ERROR_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < SOCKET_ERROR_TEST_WORKERS; index++) {
		struct socket_error_test_worker *worker = &workers[index];

		if (tasks[index])
			KUNIT_EXPECT_EQ(test, 0,
					kthread_stop_put(tasks[index]));
		else
			KUNIT_FAIL(test, "failed to launch worker %u", index);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&worker->errors));
		active_errors += worker->active_errors;
		dequeued += worker->dequeued;
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	KUNIT_EXPECT_EQ(test, 1, active_errors);
	KUNIT_EXPECT_EQ(test, 1, dequeued);
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(fixture->sk->sk_err));
	KUNIT_EXPECT_TRUE(test, skb_queue_empty(&fixture->sk->sk_error_queue));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&fixture->sk->sk_rmem_alloc));
}

#ifdef CONFIG_RUST_SOCKET_ERROR_STATE

static noinline_for_stack void
socket_error_test_expect_stage(struct kunit *test, u32 entry, u32 entry_count,
			       u32 progress_count, u32 rollback_count,
			       u32 complete_count)
{
	KUNIT_EXPECT_EQ(test, entry_count,
			rust_socket_error_test_count(
				entry, RUST_SOCKET_ERROR_TEST_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, progress_count,
			rust_socket_error_test_count(
				entry, RUST_SOCKET_ERROR_TEST_STAGE_PROGRESS));
	KUNIT_EXPECT_EQ(test, rollback_count,
			rust_socket_error_test_count(
				entry, RUST_SOCKET_ERROR_TEST_STAGE_ROLLBACK));
	KUNIT_EXPECT_EQ(test, complete_count,
			rust_socket_error_test_count(
				entry, RUST_SOCKET_ERROR_TEST_STAGE_COMPLETE));
}

static noinline_for_stack void
socket_error_test_begin_capture(struct kunit *test)
{
	rust_socket_error_test_scope(true);
	rust_socket_error_test_reset();
	rust_socket_error_test_capture(true);
}

static noinline_for_stack void
socket_error_test_expect_trace(struct kunit *test, u32 start, const u32 *codes,
			       unsigned int count)
{
	unsigned int index;

	KUNIT_EXPECT_EQ(test, start + count,
			rust_socket_error_test_trace_count());
	for (index = 0; index < count; index++)
		KUNIT_EXPECT_EQ(test, codes[index],
				rust_socket_error_test_trace_at(start + index));
}

static noinline_for_stack void
socket_error_test_native_entries(struct kunit *test)
{
	struct socket_error_test_fixture *fixture =
		socket_error_test_fixture_new(test);
	unsigned char control[CMSG_SPACE(sizeof(struct sock_extended_err))];
	unsigned char data[32] = {};
	struct sk_buff *skb;
	struct msghdr msg;
	struct kvec iov;
	struct sock *sk;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = fixture->sk;
	sock_set_flag(sk, SOCK_DEAD);

	WRITE_ONCE(sk->sk_err, EIO);
	socket_error_test_begin_capture(test);
	KUNIT_EXPECT_EQ(test, -EIO, sock_error(sk));
	rust_socket_error_test_capture(false);
	socket_error_test_expect_stage(
		test, RUST_SOCKET_ERROR_TEST_ENTRY_COLLECT, 1, 1, 0, 1);

	socket_error_test_begin_capture(test);
	sk_error_report(sk);
	rust_socket_error_test_capture(false);
	socket_error_test_expect_stage(
		test, RUST_SOCKET_ERROR_TEST_ENTRY_REPORT, 1, 1, 0, 1);

	skb = socket_error_test_skb(test, 16, 0x5a, SO_EE_ORIGIN_LOCAL, EIO);
	socket_error_test_begin_capture(test);
	KUNIT_EXPECT_EQ(test, 0, sock_queue_err_skb(sk, skb));
	rust_socket_error_test_capture(false);
	socket_error_test_expect_stage(test, RUST_SOCKET_ERROR_TEST_ENTRY_QUEUE,
				       1, 1, 0, 1);
	socket_error_test_expect_stage(
		test, RUST_SOCKET_ERROR_TEST_ENTRY_REPORT, 0, 0, 0, 0);
	skb = skb_dequeue(&sk->sk_error_queue);
	kfree_skb(skb);

	skb = socket_error_test_skb(test, 16, 0x5a, SO_EE_ORIGIN_LOCAL, EIO);
	KUNIT_EXPECT_EQ(test, 0, sock_queue_err_skb(sk, skb));
	socket_error_test_begin_capture(test);
	skb = sock_dequeue_err_skb(sk);
	rust_socket_error_test_capture(false);
	KUNIT_EXPECT_NOT_NULL(test, skb);
	socket_error_test_expect_stage(
		test, RUST_SOCKET_ERROR_TEST_ENTRY_DEQUEUE, 1, 1, 0, 1);
	socket_error_test_expect_stage(
		test, RUST_SOCKET_ERROR_TEST_ENTRY_REPORT, 0, 0, 0, 0);
	kfree_skb(skb);

	skb = socket_error_test_skb(test, 16, 0x5a, SO_EE_ORIGIN_LOCAL, EIO);
	KUNIT_EXPECT_EQ(test, 0, sock_queue_err_skb(sk, skb));
	memset(control, 0, sizeof(control));
	socket_error_test_message(&msg, &iov, data, sizeof(data), control,
				  sizeof(control));
	socket_error_test_begin_capture(test);
	KUNIT_EXPECT_EQ(test, 16,
			sock_recv_errqueue(sk, &msg, 32, SOL_IP, IP_RECVERR));
	rust_socket_error_test_capture(false);
	socket_error_test_expect_stage(test, RUST_SOCKET_ERROR_TEST_ENTRY_RECV,
				       1, 1, 0, 1);
	socket_error_test_expect_stage(
		test, RUST_SOCKET_ERROR_TEST_ENTRY_DEQUEUE, 1, 1, 0, 1);
	socket_error_test_expect_stage(
		test, RUST_SOCKET_ERROR_TEST_ENTRY_REPORT, 0, 0, 0, 0);
	KUNIT_EXPECT_EQ(test, 0U, rust_socket_error_test_failure_count());
}

static noinline_for_stack void
socket_error_test_fail_collect(struct kunit *test, struct sock *sk, u32 stage)
{
	rust_socket_error_test_capture(true);
	WRITE_ONCE(sk->sk_err, EIO);
	rust_socket_error_test_fail_next(RUST_SOCKET_ERROR_TEST_ENTRY_COLLECT,
					 stage);
	KUNIT_EXPECT_EQ(test, 0, sock_error(sk));
	rust_socket_error_test_capture(false);
	KUNIT_EXPECT_EQ(test, EIO, READ_ONCE(sk->sk_err));
	WRITE_ONCE(sk->sk_err, 0);
}

static noinline_for_stack void
socket_error_test_fail_report(struct kunit *test,
			      struct socket_error_test_fixture *fixture,
			      u32 stage)
{
	rust_socket_error_test_capture(true);
	atomic_set(&fixture->report_calls, 0);
	rust_socket_error_test_fail_next(RUST_SOCKET_ERROR_TEST_ENTRY_REPORT,
					 stage);
	sk_error_report(fixture->sk);
	rust_socket_error_test_capture(false);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&fixture->report_calls));
}

static noinline_for_stack void
socket_error_test_fail_queue(struct kunit *test, struct sock *sk, u32 stage)
{
	struct sk_buff *skb =
		socket_error_test_skb(test, 16, 0x5a, SO_EE_ORIGIN_LOCAL, EIO);

	rust_socket_error_test_capture(true);
	rust_socket_error_test_fail_next(RUST_SOCKET_ERROR_TEST_ENTRY_QUEUE,
					 stage);
	KUNIT_EXPECT_EQ(test, -ENOMEM, sock_queue_err_skb(sk, skb));
	rust_socket_error_test_capture(false);
	KUNIT_EXPECT_EQ(test, 0U, skb_queue_len(&sk->sk_error_queue));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&sk->sk_rmem_alloc));
	KUNIT_EXPECT_NULL(test, skb->sk);
	kfree_skb(skb);
}

static noinline_for_stack void
socket_error_test_fail_dequeue(struct kunit *test, struct sock *sk, u32 stage)
{
	struct sk_buff *skb =
		socket_error_test_skb(test, 16, 0x5a, SO_EE_ORIGIN_LOCAL, EIO);

	rust_socket_error_test_capture(false);
	KUNIT_ASSERT_EQ(test, 0, sock_queue_err_skb(sk, skb));
	rust_socket_error_test_capture(true);
	rust_socket_error_test_fail_next(RUST_SOCKET_ERROR_TEST_ENTRY_DEQUEUE,
					 stage);
	KUNIT_EXPECT_NULL(test, sock_dequeue_err_skb(sk));
	rust_socket_error_test_capture(false);
	KUNIT_EXPECT_EQ(test, 1U, skb_queue_len(&sk->sk_error_queue));
	skb = skb_dequeue(&sk->sk_error_queue);
	kfree_skb(skb);
}

static noinline_for_stack void
socket_error_test_fail_recv(struct kunit *test, struct sock *sk, u32 stage)
{
	unsigned char control[CMSG_SPACE(sizeof(struct sock_extended_err))];
	unsigned char data[32] = {};
	struct sk_buff *skb =
		socket_error_test_skb(test, 16, 0x5a, SO_EE_ORIGIN_LOCAL, EIO);
	struct msghdr msg;
	struct kvec iov;

	rust_socket_error_test_capture(false);
	KUNIT_ASSERT_EQ(test, 0, sock_queue_err_skb(sk, skb));
	memset(control, 0, sizeof(control));
	socket_error_test_message(&msg, &iov, data, sizeof(data), control,
				  sizeof(control));
	rust_socket_error_test_capture(true);
	rust_socket_error_test_fail_next(RUST_SOCKET_ERROR_TEST_ENTRY_RECV,
					 stage);
	KUNIT_EXPECT_EQ(test, -EAGAIN,
			sock_recv_errqueue(sk, &msg, 32, SOL_IP, IP_RECVERR));
	rust_socket_error_test_capture(false);
	KUNIT_EXPECT_EQ(test, 0, msg.msg_flags);
	KUNIT_EXPECT_EQ(test, 1U, skb_queue_len(&sk->sk_error_queue));
	skb = skb_dequeue(&sk->sk_error_queue);
	kfree_skb(skb);
}

static noinline_for_stack void
socket_error_test_native_failures(struct kunit *test)
{
	struct socket_error_test_fixture *fixture =
		socket_error_test_fixture_new(test);
	u32 stage;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	socket_error_test_begin_capture(test);
	for (stage = RUST_SOCKET_ERROR_TEST_STAGE_ENTRY;
	     stage <= RUST_SOCKET_ERROR_TEST_STAGE_PROGRESS; stage++) {
		socket_error_test_fail_collect(test, fixture->sk, stage);
		socket_error_test_fail_report(test, fixture, stage);
		socket_error_test_fail_queue(test, fixture->sk, stage);
		socket_error_test_fail_dequeue(test, fixture->sk, stage);
		socket_error_test_fail_recv(test, fixture->sk, stage);
	}
	rust_socket_error_test_capture(false);

	KUNIT_EXPECT_EQ(test, 10U, rust_socket_error_test_failure_count());
	socket_error_test_expect_stage(
		test, RUST_SOCKET_ERROR_TEST_ENTRY_COLLECT, 2, 1, 2, 0);
	socket_error_test_expect_stage(
		test, RUST_SOCKET_ERROR_TEST_ENTRY_REPORT, 2, 1, 2, 0);
	socket_error_test_expect_stage(test, RUST_SOCKET_ERROR_TEST_ENTRY_QUEUE,
				       2, 1, 2, 0);
	socket_error_test_expect_stage(
		test, RUST_SOCKET_ERROR_TEST_ENTRY_DEQUEUE, 2, 1, 2, 0);
	socket_error_test_expect_stage(test, RUST_SOCKET_ERROR_TEST_ENTRY_RECV,
				       2, 1, 2, 0);
}

static noinline_for_stack void
socket_error_test_order_collect(struct kunit *test, struct sock *sk)
{
	static const u32 active_trace[] = {
		RUST_SOCKET_ERROR_TEST_TRACE_ACTIVE_READ,
		RUST_SOCKET_ERROR_TEST_TRACE_ACTIVE_EXCHANGE,
	};
	static const u32 clear_trace[] = {
		RUST_SOCKET_ERROR_TEST_TRACE_ACTIVE_READ,
	};

	WRITE_ONCE(sk->sk_err, EIO);
	socket_error_test_begin_capture(test);
	KUNIT_EXPECT_EQ(test, -EIO, sock_error(sk));
	socket_error_test_expect_trace(test, 0, active_trace,
				       ARRAY_SIZE(active_trace));

	socket_error_test_begin_capture(test);
	KUNIT_EXPECT_EQ(test, 0, sock_error(sk));
	socket_error_test_expect_trace(test, 0, clear_trace,
				       ARRAY_SIZE(clear_trace));
	rust_socket_error_test_capture(false);
}

static noinline_for_stack void
socket_error_test_order_report(struct kunit *test, struct sock *sk)
{
	static const u32 inet_trace[] = {
		RUST_SOCKET_ERROR_TEST_TRACE_REPORT_CALLBACK,
		RUST_SOCKET_ERROR_TEST_TRACE_REPORT_FAMILY,
		RUST_SOCKET_ERROR_TEST_TRACE_REPORT_TRACE,
	};
	static const u32 family_trace[] = {
		RUST_SOCKET_ERROR_TEST_TRACE_REPORT_CALLBACK,
		RUST_SOCKET_ERROR_TEST_TRACE_REPORT_FAMILY,
	};

	sk->sk_family = AF_INET;
	socket_error_test_begin_capture(test);
	sk_error_report(sk);
	socket_error_test_expect_trace(test, 0, inet_trace,
				       ARRAY_SIZE(inet_trace));

	sk->sk_family = AF_UNIX;
	socket_error_test_begin_capture(test);
	sk_error_report(sk);
	socket_error_test_expect_trace(test, 0, family_trace,
				       ARRAY_SIZE(family_trace));
	rust_socket_error_test_capture(false);
}

static noinline_for_stack void
socket_error_test_order_queue(struct kunit *test,
			      struct socket_error_test_fixture *fixture)
{
	static const u32 reject_trace[] = {
		RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_RMEM,
		RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_RCVBUF,
		RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_CAPACITY,
	};
	static const u32 success_trace[] = {
		RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_RMEM,
		RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_RCVBUF,
		RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_CAPACITY,
		RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_ORPHAN,
		RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_SET_SK,
		RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_SET_DESTRUCTOR,
		RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_ACCOUNT,
		RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_MARK,
		RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_FORCE_DST,
		RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_TAIL,
		RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_DEAD,
	};
	struct sk_buff *skb;
	struct sock *sk = fixture->sk;

	skb = socket_error_test_skb(test, 16, 0x5a, SO_EE_ORIGIN_LOCAL, EIO);
	WRITE_ONCE(sk->sk_rcvbuf, skb->truesize);
	socket_error_test_begin_capture(test);
	KUNIT_EXPECT_EQ(test, -ENOMEM, sock_queue_err_skb(sk, skb));
	socket_error_test_expect_trace(test, 0, reject_trace,
				       ARRAY_SIZE(reject_trace));
	kfree_skb(skb);

	WRITE_ONCE(sk->sk_rcvbuf, 1 << 20);
	sock_set_flag(sk, SOCK_DEAD);
	skb = socket_error_test_skb(test, 16, 0x5a, SO_EE_ORIGIN_LOCAL, EIO);
	socket_error_test_begin_capture(test);
	KUNIT_EXPECT_EQ(test, 0, sock_queue_err_skb(sk, skb));
	socket_error_test_expect_trace(test, 0, success_trace,
				       ARRAY_SIZE(success_trace));
	rust_socket_error_test_capture(false);
	skb = skb_dequeue(&sk->sk_error_queue);
	kfree_skb(skb);
}

static noinline_for_stack void
socket_error_test_order_dequeue(struct kunit *test,
				struct socket_error_test_fixture *fixture)
{
	static const u32 adjacent_trace[] = {
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_EMPTY,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_LOCK,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_POP,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_PEEK,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_NEXT_ORIGIN,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_SET_ERROR,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_UNLOCK,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_CURRENT_ORIGIN,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_REPORT,
		RUST_SOCKET_ERROR_TEST_TRACE_REPORT_CALLBACK,
		RUST_SOCKET_ERROR_TEST_TRACE_REPORT_FAMILY,
	};
	static const u32 last_trace[] = {
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_EMPTY,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_LOCK,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_POP,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_PEEK,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_UNLOCK,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_CURRENT_ORIGIN,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_CLEAR,
	};
	static const u32 empty_trace[] = {
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_EMPTY,
	};
	struct sk_buff *first, *second, *skb;
	struct sock *sk = fixture->sk;

	sk->sk_family = AF_UNIX;
	first = socket_error_test_skb(test, 16, 0x51, SO_EE_ORIGIN_ICMP,
				      ECONNREFUSED);
	second = socket_error_test_skb(test, 16, 0x52, SO_EE_ORIGIN_ICMP6,
				       EHOSTUNREACH);
	KUNIT_ASSERT_EQ(test, 0, sock_queue_err_skb(sk, first));
	KUNIT_ASSERT_EQ(test, 0, sock_queue_err_skb(sk, second));

	socket_error_test_begin_capture(test);
	skb = sock_dequeue_err_skb(sk);
	socket_error_test_expect_trace(test, 0, adjacent_trace,
				       ARRAY_SIZE(adjacent_trace));
	KUNIT_EXPECT_PTR_EQ(test, first, skb);
	kfree_skb(skb);
	skb = skb_dequeue(&sk->sk_error_queue);
	kfree_skb(skb);

	skb = socket_error_test_skb(test, 16, 0x52, SO_EE_ORIGIN_ICMP,
				    ECONNREFUSED);
	KUNIT_ASSERT_EQ(test, 0, sock_queue_err_skb(sk, skb));
	socket_error_test_begin_capture(test);
	skb = sock_dequeue_err_skb(sk);
	socket_error_test_expect_trace(test, 0, last_trace,
				       ARRAY_SIZE(last_trace));
	KUNIT_EXPECT_NOT_NULL(test, skb);
	kfree_skb(skb);

	socket_error_test_begin_capture(test);
	KUNIT_EXPECT_NULL(test, sock_dequeue_err_skb(sk));
	socket_error_test_expect_trace(test, 0, empty_trace,
				       ARRAY_SIZE(empty_trace));
	rust_socket_error_test_capture(false);
}

static noinline_for_stack void
socket_error_test_order_recv(struct kunit *test,
			     struct socket_error_test_fixture *fixture)
{
	static const u32 success_trace[] = {
		RUST_SOCKET_ERROR_TEST_TRACE_RECV_DEQUEUE,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_EMPTY,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_LOCK,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_POP,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_PEEK,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_UNLOCK,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_CURRENT_ORIGIN,
		RUST_SOCKET_ERROR_TEST_TRACE_RECV_LENGTH,
		RUST_SOCKET_ERROR_TEST_TRACE_RECV_COPY,
		RUST_SOCKET_ERROR_TEST_TRACE_RECV_TIMESTAMP,
		RUST_SOCKET_ERROR_TEST_TRACE_RECV_EXTENDED,
		RUST_SOCKET_ERROR_TEST_TRACE_RECV_CMSG,
		RUST_SOCKET_ERROR_TEST_TRACE_RECV_FLAGS,
		RUST_SOCKET_ERROR_TEST_TRACE_RECV_FREE,
	};
	static const u32 empty_trace[] = {
		RUST_SOCKET_ERROR_TEST_TRACE_RECV_DEQUEUE,
		RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_EMPTY,
		RUST_SOCKET_ERROR_TEST_TRACE_RECV_EMPTY,
	};
	unsigned char control[CMSG_SPACE(sizeof(struct sock_extended_err))];
	unsigned char data[32] = {};
	struct sk_buff *skb;
	struct msghdr msg;
	struct kvec iov;
	struct sock *sk = fixture->sk;

	skb = socket_error_test_skb(test, 16, 0x5a, SO_EE_ORIGIN_LOCAL, EIO);
	KUNIT_ASSERT_EQ(test, 0, sock_queue_err_skb(sk, skb));
	memset(control, 0, sizeof(control));
	socket_error_test_message(&msg, &iov, data, sizeof(data), control,
				  sizeof(control));
	socket_error_test_begin_capture(test);
	KUNIT_EXPECT_EQ(test, 16,
			sock_recv_errqueue(sk, &msg, 32, SOL_IP, IP_RECVERR));
	socket_error_test_expect_trace(test, 0, success_trace,
				       ARRAY_SIZE(success_trace));

	memset(control, 0, sizeof(control));
	socket_error_test_message(&msg, &iov, data, sizeof(data), control,
				  sizeof(control));
	socket_error_test_begin_capture(test);
	KUNIT_EXPECT_EQ(test, -EAGAIN,
			sock_recv_errqueue(sk, &msg, 32, SOL_IP, IP_RECVERR));
	socket_error_test_expect_trace(test, 0, empty_trace,
				       ARRAY_SIZE(empty_trace));
	rust_socket_error_test_capture(false);
}

static noinline_for_stack void
socket_error_test_native_order(struct kunit *test)
{
	struct socket_error_test_fixture *fixture =
		socket_error_test_fixture_new(test);

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	socket_error_test_order_collect(test, fixture->sk);
	socket_error_test_order_report(test, fixture->sk);
	socket_error_test_order_queue(test, fixture);
	socket_error_test_order_dequeue(test, fixture);
	socket_error_test_order_recv(test, fixture);
	rust_socket_error_test_capture(false);
}

#endif /* CONFIG_RUST_SOCKET_ERROR_STATE */

static struct kunit_case socket_error_test_cases[] = {
	KUNIT_CASE(socket_error_test_collect_clear),
	KUNIT_CASE(socket_error_test_report_callback),
	KUNIT_CASE(socket_error_test_queue_success),
	KUNIT_CASE(socket_error_test_queue_rejection),
	KUNIT_CASE(socket_error_test_dequeue_reconcile),
	KUNIT_CASE(socket_error_test_recv_success),
	KUNIT_CASE(socket_error_test_recv_truncate),
	KUNIT_CASE(socket_error_test_recv_copy_failure),
	KUNIT_CASE(socket_error_test_concurrent),
#ifdef CONFIG_RUST_SOCKET_ERROR_STATE
	KUNIT_CASE(socket_error_test_native_entries),
	KUNIT_CASE(socket_error_test_native_failures),
	KUNIT_CASE(socket_error_test_native_order),
#endif
	{}
};

static struct kunit_suite socket_error_test_suite = {
	.name = "socket_error_state",
	.test_cases = socket_error_test_cases,
};

kunit_test_suite(socket_error_test_suite);
