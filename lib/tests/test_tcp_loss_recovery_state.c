// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/in.h>
#include <linux/net.h>
#include <linux/rtnetlink.h>
#include <linux/skbuff.h>
#include <linux/socket.h>
#include <linux/tcp-loss-recovery-state-rust.h>
#include <linux/workqueue.h>
#include <net/inet_common.h>
#include <net/net_namespace.h>
#include <net/sock.h>
#include <net/tcp.h>

#define TCP_LOSS_TEST_WORKERS 4
#define TCP_LOSS_TEST_TIMEOUT (20 * HZ)

struct tcp_loss_test_worker {
	struct completion done;
	struct work_struct work;
	atomic_t errors;
};

static void tcp_loss_test_release_socket(void *data)
{
	struct socket *sock = data;

	sock_release(sock);
}

static struct socket *tcp_loss_test_socket(struct kunit *test)
{
	struct socket *sock = NULL;
	int error;

	error = sock_create_kern(&init_net, AF_INET, SOCK_STREAM, IPPROTO_TCP,
				 &sock);
	KUNIT_ASSERT_EQ(test, 0, error);
	KUNIT_ASSERT_NOT_NULL(test, sock);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, tcp_loss_test_release_socket,
					 sock));
	return sock;
}

static struct sk_buff *tcp_loss_test_skb(u32 seq, u32 end_seq, u8 sacked)
{
	struct sk_buff *skb;

	skb = alloc_skb(256, GFP_KERNEL);
	if (!skb)
		return NULL;
	TCP_SKB_CB(skb)->seq = seq;
	TCP_SKB_CB(skb)->end_seq = end_seq;
	TCP_SKB_CB(skb)->sacked = sacked;
	tcp_skb_pcount_set(skb, 1);
	INIT_LIST_HEAD(&skb->tcp_tsorted_anchor);
	return skb;
}

static void tcp_loss_test_release_skb(struct sk_buff *skb)
{
	if (!list_empty(&skb->tcp_tsorted_anchor))
		list_del_init(&skb->tcp_tsorted_anchor);
	tcp_skb_tsorted_anchor_cleanup(skb);
	kfree_skb(skb);
}

static void tcp_loss_test_clear_retrans(struct kunit *test)
{
	struct tcp_sock *tp;
	struct socket *sock;

	sock = tcp_loss_test_socket(test);
	tp = tcp_sk(sock->sk);
	tp->retrans_out = 3;
	tp->lost_out = 4;
	tp->undo_marker = 5;
	tp->undo_retrans = 6;
	tp->sacked_out = 7;
	tp->rto_stamp = 8;
	tp->total_rto = 9;
	tp->total_rto_recoveries = 10;
	tp->total_rto_time = 11;

	tcp_clear_retrans(tp);

	KUNIT_EXPECT_EQ(test, 0, tp->retrans_out);
	KUNIT_EXPECT_EQ(test, 0, tp->lost_out);
	KUNIT_EXPECT_EQ(test, 0, tp->undo_marker);
	KUNIT_EXPECT_EQ(test, -1, tp->undo_retrans);
	KUNIT_EXPECT_EQ(test, 0, tp->sacked_out);
	KUNIT_EXPECT_EQ(test, 0, tp->rto_stamp);
	KUNIT_EXPECT_EQ(test, 0, tp->total_rto);
	KUNIT_EXPECT_EQ(test, 0, tp->total_rto_recoveries);
	KUNIT_EXPECT_EQ(test, 0, tp->total_rto_time);
}

static void tcp_loss_test_mark_skb_lost(struct kunit *test)
{
	struct sk_buff *first;
	struct sk_buff *second;
	struct tcp_sock *tp;
	struct socket *sock;

	sock = tcp_loss_test_socket(test);
	tp = tcp_sk(sock->sk);
	first = tcp_loss_test_skb(100, 200, 0);
	second = tcp_loss_test_skb(200, 300, TCPCB_LOST | TCPCB_SACKED_RETRANS);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);

	tp->retrans_out = 2;
	tp->lost_out = 0;
	tp->lost = 0;
	tp->retransmit_skb_hint = NULL;
	tcp_mark_skb_lost(sock->sk, first);
	KUNIT_EXPECT_EQ(test, 1, tp->lost_out);
	KUNIT_EXPECT_EQ(test, 1, tp->lost);
	KUNIT_EXPECT_EQ(test, 2, tp->retrans_out);
	KUNIT_EXPECT_TRUE(test, TCP_SKB_CB(first)->sacked & TCPCB_LOST);
	KUNIT_EXPECT_PTR_EQ(test, first, tp->retransmit_skb_hint);

	tp->lost_out = 1;
	tp->lost = 1;
	tcp_mark_skb_lost(sock->sk, second);
	KUNIT_EXPECT_EQ(test, 1, tp->retrans_out);
	KUNIT_EXPECT_EQ(test, 1, tp->lost_out);
	KUNIT_EXPECT_EQ(test, 2, tp->lost);
	KUNIT_EXPECT_FALSE(test,
			   TCP_SKB_CB(second)->sacked & TCPCB_SACKED_RETRANS);
	KUNIT_EXPECT_TRUE(test, TCP_SKB_CB(second)->sacked & TCPCB_LOST);

	tcp_loss_test_release_skb(first);
	tcp_loss_test_release_skb(second);
}

static void tcp_loss_test_rack_skb_timeout(struct kunit *test)
{
	struct sk_buff *skb;
	struct tcp_sock *tp;
	struct socket *sock;

	sock = tcp_loss_test_socket(test);
	tp = tcp_sk(sock->sk);
	skb = tcp_loss_test_skb(100, 200, 0);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	skb->skb_mstamp_ns = 1000ULL * NSEC_PER_USEC;
	tp->tcp_mstamp = 2000;
	tp->rack.rtt_us = 500;

	KUNIT_EXPECT_EQ(test, -400, tcp_rack_skb_timeout(tp, skb, 100));
	skb->skb_mstamp_ns = 1900ULL * NSEC_PER_USEC;
	KUNIT_EXPECT_EQ(test, 500, tcp_rack_skb_timeout(tp, skb, 100));

	tcp_loss_test_release_skb(skb);
}

static void tcp_loss_test_rack_mark_lost(struct kunit *test)
{
	struct sk_buff *expired;
	struct sk_buff *recent;
	struct tcp_sock *tp;
	struct socket *sock;

	sock = tcp_loss_test_socket(test);
	tp = tcp_sk(sock->sk);
	expired = tcp_loss_test_skb(100, 200, 0);
	recent = tcp_loss_test_skb(200, 300, 0);
	KUNIT_ASSERT_NOT_NULL(test, expired);
	KUNIT_ASSERT_NOT_NULL(test, recent);

	expired->skb_mstamp_ns = 1000ULL * NSEC_PER_USEC;
	recent->skb_mstamp_ns = 1950ULL * NSEC_PER_USEC;
	list_add_tail(&expired->tcp_tsorted_anchor, &tp->tsorted_sent_queue);
	list_add_tail(&recent->tcp_tsorted_anchor, &tp->tsorted_sent_queue);
	tp->rack.advanced = 1;
	tp->rack.rtt_us = 100;
	tp->rack.mstamp = 2000;
	tp->rack.end_seq = 300;
	tp->rack.reo_wnd_steps = 0;
	tp->tcp_mstamp = 2000;
	tp->reord_seen = 1;
	tp->packets_out = 2;
	tp->lost_out = 0;
	tp->lost = 0;

	KUNIT_EXPECT_TRUE(test, tcp_rack_mark_lost(sock->sk));
	KUNIT_EXPECT_FALSE(test, tp->rack.advanced);
	KUNIT_EXPECT_TRUE(test, TCP_SKB_CB(expired)->sacked & TCPCB_LOST);
	KUNIT_EXPECT_FALSE(test, TCP_SKB_CB(recent)->sacked & TCPCB_LOST);
	KUNIT_EXPECT_TRUE(test, list_empty(&expired->tcp_tsorted_anchor));
	KUNIT_EXPECT_FALSE(test, list_empty(&recent->tcp_tsorted_anchor));

	list_del_init(&recent->tcp_tsorted_anchor);
	tcp_loss_test_release_skb(expired);
	tcp_loss_test_release_skb(recent);
}

static void tcp_loss_test_rack_sorted_boundary(struct kunit *test)
{
	struct sk_buff *first;
	struct sk_buff *second;
	struct tcp_sock *tp;
	struct socket *sock;

	sock = tcp_loss_test_socket(test);
	tp = tcp_sk(sock->sk);
	first = tcp_loss_test_skb(100, 200, 0);
	second = tcp_loss_test_skb(200, 300, 0);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);

	first->skb_mstamp_ns = 2000ULL * NSEC_PER_USEC;
	second->skb_mstamp_ns = 1000ULL * NSEC_PER_USEC;
	list_add_tail(&first->tcp_tsorted_anchor, &tp->tsorted_sent_queue);
	list_add_tail(&second->tcp_tsorted_anchor, &tp->tsorted_sent_queue);
	tp->rack.advanced = 1;
	tp->rack.rtt_us = 100;
	tp->rack.mstamp = 2000;
	tp->rack.end_seq = 200;
	tp->rack.reo_wnd_steps = 0;
	tp->tcp_mstamp = 3000;
	tp->reord_seen = 1;

	KUNIT_EXPECT_FALSE(test, tcp_rack_mark_lost(sock->sk));
	KUNIT_EXPECT_FALSE(test, TCP_SKB_CB(first)->sacked & TCPCB_LOST);
	KUNIT_EXPECT_FALSE(test, TCP_SKB_CB(second)->sacked & TCPCB_LOST);

	list_del_init(&first->tcp_tsorted_anchor);
	list_del_init(&second->tcp_tsorted_anchor);
	tcp_loss_test_release_skb(first);
	tcp_loss_test_release_skb(second);
}

static void tcp_loss_test_rack_reo_timeout(struct kunit *test)
{
	struct inet_connection_sock *icsk;
	struct sk_buff *expired;
	struct tcp_sock *tp;
	struct socket *sock;
#if defined(CONFIG_RUST_TCP_LOSS_RECOVERY_STATE) && \
	defined(CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST)
	unsigned long reo_xmit;
#endif

	sock = tcp_loss_test_socket(test);
	tp = tcp_sk(sock->sk);
	icsk = inet_csk(sock->sk);
	expired = tcp_loss_test_skb(100, 200, 0);
	KUNIT_ASSERT_NOT_NULL(test, expired);

	expired->skb_mstamp_ns = 1000ULL * NSEC_PER_USEC;
	list_add_tail(&expired->tcp_tsorted_anchor, &tp->tsorted_sent_queue);
	tp->rack.rtt_us = 100;
	tp->rack.mstamp = 2000;
	tp->rack.end_seq = 200;
	tp->rack.reo_wnd_steps = 0;
	tp->tcp_mstamp = 2000;
	tp->reord_seen = 1;
	tp->packets_out = 1;
	tp->lost_out = 0;
	tp->retrans_out = 0;
	tp->sacked_out = 0;
	tp->lost = 0;
	tp->snd_cwnd = 10;
	icsk->icsk_ca_state = TCP_CA_Open;
	icsk->icsk_pending = ICSK_TIME_RETRANS;
#if defined(CONFIG_RUST_TCP_LOSS_RECOVERY_STATE) && \
	defined(CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST)
	rust_tcp_loss_test_reset();
	rust_tcp_loss_test_fail_next(RUST_TCP_LOSS_STAGE_RACK_REO_XMIT);
#endif

	tcp_rack_reo_timeout(sock->sk);

	KUNIT_EXPECT_EQ(test, TCP_CA_Recovery,
			(unsigned int)icsk->icsk_ca_state);
	KUNIT_EXPECT_EQ(test, 1, tp->lost_out);
	KUNIT_EXPECT_TRUE(test, TCP_SKB_CB(expired)->sacked & TCPCB_LOST);
#if defined(CONFIG_RUST_TCP_LOSS_RECOVERY_STATE) && \
	defined(CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST)
	reo_xmit = rust_tcp_loss_test_count(RUST_TCP_LOSS_STAGE_RACK_REO_XMIT);
	KUNIT_EXPECT_GT(test, reo_xmit, 0);
	rust_tcp_loss_test_reset();
#endif
	tcp_loss_test_release_skb(expired);
}

static void tcp_loss_test_newreno_mark_lost(struct kunit *test)
{
	struct sk_buff *skb;
	struct tcp_sock *tp;
	struct socket *sock;

	sock = tcp_loss_test_socket(test);
	tp = tcp_sk(sock->sk);
	skb = tcp_loss_test_skb(100, 200, 0);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	tcp_rbtree_insert(&sock->sk->tcp_rtx_queue, skb);
	tp->rx_opt.sack_ok = 0;
	tp->reordering = 3;
	tp->sacked_out = 3;
	tp->lost_out = 0;
	tp->retrans_out = 0;
	tp->lost = 0;
	inet_csk(sock->sk)->icsk_ca_state = TCP_CA_Open;

	tcp_newreno_mark_lost(sock->sk, false);

	KUNIT_EXPECT_TRUE(test, TCP_SKB_CB(skb)->sacked & TCPCB_LOST);
	KUNIT_EXPECT_EQ(test, 1, tp->lost_out);
	KUNIT_EXPECT_PTR_EQ(test, skb, tp->retransmit_skb_hint);

	rb_erase(&skb->rbnode, &sock->sk->tcp_rtx_queue);
	tcp_loss_test_release_skb(skb);
}

static void tcp_loss_test_enter_recovery(struct kunit *test)
{
	struct inet_connection_sock *icsk;
	struct tcp_sock *tp;
	struct socket *sock;

	sock = tcp_loss_test_socket(test);
	tp = tcp_sk(sock->sk);
	icsk = inet_csk(sock->sk);
	icsk->icsk_ca_state = TCP_CA_Open;
	tp->snd_cwnd = 100;
	tp->snd_ssthresh = 1000;
	tp->snd_una = 1000;
	tp->snd_nxt = 2000;
	tp->retrans_out = 2;
	tp->tlp_high_seq = 1500;
	tp->tlp_retrans = 1;
	tp->prior_ssthresh = 77;

	tcp_enter_recovery(sock->sk, false);

	KUNIT_EXPECT_EQ(test, TCP_CA_Recovery,
			(unsigned int)icsk->icsk_ca_state);
	KUNIT_EXPECT_EQ(test, 1000, tp->undo_marker);
	KUNIT_EXPECT_EQ(test, 3, tp->undo_retrans);
	KUNIT_EXPECT_EQ(test, 1000, tp->prior_ssthresh);
	KUNIT_EXPECT_EQ(test, 2000, tp->high_seq);
	KUNIT_EXPECT_EQ(test, 0, tp->tlp_high_seq);
	KUNIT_EXPECT_EQ(test, 100, tp->prior_cwnd);
	KUNIT_EXPECT_EQ(test, 0, tp->prr_delivered);
	KUNIT_EXPECT_EQ(test, 0, tp->prr_out);
}

static int tcp_loss_test_worker_cycle(void)
{
	struct sk_buff *skb;
	struct tcp_sock *tp;
	struct socket *sock;
	int error;

	error = sock_create_kern(&init_net, AF_INET, SOCK_STREAM, IPPROTO_TCP,
				 &sock);
	if (error)
		return error;
	skb = tcp_loss_test_skb(100, 200, 0);
	if (!skb) {
		sock_release(sock);
		return -ENOMEM;
	}
	tp = tcp_sk(sock->sk);
	tp->retrans_out = 4;
	tp->lost_out = 0;
	tcp_mark_skb_lost(sock->sk, skb);
	if (!(TCP_SKB_CB(skb)->sacked & TCPCB_LOST) || tp->lost_out != 1)
		error = -EINVAL;
	tcp_clear_retrans(tp);
	if (tp->retrans_out || tp->lost_out)
		error = -EINVAL;
	tcp_loss_test_release_skb(skb);
	sock_release(sock);
	return error;
}

static void tcp_loss_test_worker(struct work_struct *work)
{
	struct tcp_loss_test_worker *worker =
		container_of(work, struct tcp_loss_test_worker, work);
	unsigned int index;

	for (index = 0; index < 3; index++) {
		if (tcp_loss_test_worker_cycle())
			atomic_inc(&worker->errors);
	}
	complete(&worker->done);
}

static void tcp_loss_test_concurrent(struct kunit *test)
{
	struct tcp_loss_test_worker workers[TCP_LOSS_TEST_WORKERS] = {};
	const unsigned long timeout = TCP_LOSS_TEST_TIMEOUT;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		INIT_WORK(&workers[index].work, tcp_loss_test_worker);
		KUNIT_ASSERT_TRUE(test, schedule_work(&workers[index].work));
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		unsigned long completed;

		completed = wait_for_completion_timeout(&workers[index].done,
							timeout);
		KUNIT_EXPECT_GT(test, completed, 0);
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		cancel_work_sync(&workers[index].work);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
}

#if defined(CONFIG_RUST_TCP_LOSS_RECOVERY_STATE) && \
	defined(CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST)
static void tcp_loss_test_failure_injection(struct kunit *test)
{
	static const unsigned int stages[] = {
		RUST_TCP_LOSS_STAGE_CLEAR_ENTRY,
		RUST_TCP_LOSS_STAGE_MARK_ENTRY,
		RUST_TCP_LOSS_STAGE_MARK_NEW,
		RUST_TCP_LOSS_STAGE_RACK_TIMEOUT_ENTRY,
		RUST_TCP_LOSS_STAGE_RACK_MARK_ENTRY,
		RUST_TCP_LOSS_STAGE_RACK_DETECT_LOST,
		RUST_TCP_LOSS_STAGE_NEWRENO_ENTRY,
		RUST_TCP_LOSS_STAGE_RECOVERY_ENTRY,
		RUST_TCP_LOSS_STAGE_RECOVERY_STATE,
	};
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(stages); index++) {
		struct inet_connection_sock *icsk;
		struct sk_buff *skb = NULL;
		struct tcp_sock *tp;
		struct socket *sock;
		unsigned int stage = stages[index];

		sock = tcp_loss_test_socket(test);
		tp = tcp_sk(sock->sk);
		icsk = inet_csk(sock->sk);
		rust_tcp_loss_test_reset();
		rust_tcp_loss_test_fail_next(stage);
		switch (stage) {
		case RUST_TCP_LOSS_STAGE_CLEAR_ENTRY:
			tp->retrans_out = 3;
			tcp_clear_retrans(tp);
			KUNIT_EXPECT_EQ(test, 3, tp->retrans_out);
			break;
		case RUST_TCP_LOSS_STAGE_MARK_ENTRY:
		case RUST_TCP_LOSS_STAGE_MARK_NEW:
			skb = tcp_loss_test_skb(100, 200, 0);
			KUNIT_ASSERT_NOT_NULL(test, skb);
			tcp_mark_skb_lost(sock->sk, skb);
			KUNIT_EXPECT_FALSE(test, TCP_SKB_CB(skb)->sacked &
							 TCPCB_LOST);
			break;
		case RUST_TCP_LOSS_STAGE_RACK_TIMEOUT_ENTRY:
			skb = tcp_loss_test_skb(100, 200, 0);
			KUNIT_ASSERT_NOT_NULL(test, skb);
			KUNIT_EXPECT_EQ(test, 0,
					tcp_rack_skb_timeout(tp, skb, 0));
			break;
		case RUST_TCP_LOSS_STAGE_RACK_MARK_ENTRY:
			tcp_rack_mark_lost(sock->sk);
			break;
		case RUST_TCP_LOSS_STAGE_RACK_DETECT_LOST:
			skb = tcp_loss_test_skb(100, 200, 0);
			KUNIT_ASSERT_NOT_NULL(test, skb);
			skb->skb_mstamp_ns = 1000ULL * NSEC_PER_USEC;
			list_add_tail(&skb->tcp_tsorted_anchor,
				      &tp->tsorted_sent_queue);
			tp->rack.advanced = 1;
			tp->rack.mstamp = 2000;
			tp->rack.end_seq = 200;
			tp->rack.rtt_us = 100;
			tp->rack.reo_wnd_steps = 0;
			tp->tcp_mstamp = 2000;
			tp->reord_seen = 1;
			tcp_rack_mark_lost(sock->sk);
			KUNIT_EXPECT_FALSE(test, TCP_SKB_CB(skb)->sacked &
							 TCPCB_LOST);
			break;
		case RUST_TCP_LOSS_STAGE_NEWRENO_ENTRY:
			tcp_newreno_mark_lost(sock->sk, false);
			break;
		case RUST_TCP_LOSS_STAGE_RECOVERY_ENTRY:
		case RUST_TCP_LOSS_STAGE_RECOVERY_STATE:
			icsk->icsk_ca_state = TCP_CA_Open;
			tcp_enter_recovery(sock->sk, false);
			KUNIT_EXPECT_EQ(test, TCP_CA_Open,
					(unsigned int)icsk->icsk_ca_state);
			break;
		}
		KUNIT_EXPECT_GT_MSG(test, rust_tcp_loss_test_count(stage), 0,
				    "stage=%u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1, rust_tcp_loss_test_failure_count(),
				    "stage=%u", stage);
		if (skb)
			tcp_loss_test_release_skb(skb);
		rust_tcp_loss_test_reset();
	}
}
#endif

static struct kunit_case tcp_loss_test_cases[] = {
	KUNIT_CASE(tcp_loss_test_clear_retrans),
	KUNIT_CASE(tcp_loss_test_mark_skb_lost),
	KUNIT_CASE(tcp_loss_test_rack_skb_timeout),
	KUNIT_CASE(tcp_loss_test_rack_mark_lost),
	KUNIT_CASE(tcp_loss_test_rack_sorted_boundary),
	KUNIT_CASE(tcp_loss_test_rack_reo_timeout),
	KUNIT_CASE(tcp_loss_test_newreno_mark_lost),
	KUNIT_CASE(tcp_loss_test_enter_recovery),
	KUNIT_CASE(tcp_loss_test_concurrent),
#if defined(CONFIG_RUST_TCP_LOSS_RECOVERY_STATE) && \
	defined(CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST)
	KUNIT_CASE(tcp_loss_test_failure_injection),
#endif
	{}
};

static struct kunit_suite tcp_loss_test_suite = {
	.name = "tcp_loss_recovery_state",
	.test_cases = tcp_loss_test_cases,
};

kunit_test_suite(tcp_loss_test_suite);
