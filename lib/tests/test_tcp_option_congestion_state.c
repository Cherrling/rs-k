// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/kthread.h>
#include <linux/rcupdate.h>
#include <linux/tcp-option-congestion-state-rust.h>
#include <net/tcp.h>

#define TCP_OPTION_TEST_TIMEOUT_MS 5000
#define TCP_OPTION_TEST_WORKERS 4
#define TCP_OPTION_TEST_ITERATIONS 4096

struct tcp_option_test_context {
	struct tcp_sock *tp;
	struct completion started;
	struct completion done;
	atomic_t stop;
	atomic_t iterations;
	atomic_t errors;
};

static void tcp_option_test_init(struct tcp_sock *tp)
{
	memset(tp, 0, sizeof(*tp));
	tp->max_window = 2000;
	tp->tcp_header_len = 20;
	tp->inet_conn.icsk_rto_max = 2 * HZ;
	tp->inet_conn.icsk_rto_min = HZ / 10;
}

static struct sock *tcp_option_test_sk(struct tcp_sock *tp)
{
	return &tp->inet_conn.icsk_inet.sk;
}

static u32 tcp_option_test_rto_min(const struct sock *sk)
{
	u32 rto_min;

	rcu_read_lock();
	rto_min = tcp_rto_min(sk);
	rcu_read_unlock();

	return rto_min;
}

static struct tcp_sock *tcp_option_test_alloc(struct kunit *test)
{
	return kunit_kzalloc(test, sizeof(struct tcp_sock), GFP_KERNEL);
}

#ifdef CONFIG_RUST_TCP_OPTION_CONGESTION_STATE
static void tcp_option_test_fail(unsigned int stage)
{
	rust_tcp_option_congestion_test_fail_next(stage);
}

#define TCP_OPTION_TEST_FAIL(name) \
	tcp_option_test_fail(RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_##name)
#endif

static void tcp_option_test_ecn_modes(struct kunit *test)
{
	struct tcp_sock *tp = tcp_option_test_alloc(test);

	KUNIT_ASSERT_NOT_NULL(test, tp);
	tcp_option_test_init(tp);

	KUNIT_EXPECT_FALSE(test, tcp_ecn_mode_any(tp));
	KUNIT_EXPECT_FALSE(test, tcp_ecn_mode_rfc3168(tp));
	KUNIT_EXPECT_FALSE(test, tcp_ecn_mode_accecn(tp));
	KUNIT_EXPECT_TRUE(test, tcp_ecn_disabled(tp));
	KUNIT_EXPECT_FALSE(test, tcp_ecn_mode_pending(tp));

	tp->ecn_flags = TCP_ECN_MODE_RFC3168;
	KUNIT_EXPECT_TRUE(test, tcp_ecn_mode_any(tp));
	KUNIT_EXPECT_TRUE(test, tcp_ecn_mode_rfc3168(tp));
	KUNIT_EXPECT_FALSE(test, tcp_ecn_mode_accecn(tp));
	KUNIT_EXPECT_FALSE(test, tcp_ecn_disabled(tp));
	KUNIT_EXPECT_FALSE(test, tcp_ecn_mode_pending(tp));

	tp->ecn_flags = TCP_ECN_MODE_ACCECN;
	KUNIT_EXPECT_TRUE(test, tcp_ecn_mode_any(tp));
	KUNIT_EXPECT_FALSE(test, tcp_ecn_mode_rfc3168(tp));
	KUNIT_EXPECT_TRUE(test, tcp_ecn_mode_accecn(tp));
	KUNIT_EXPECT_FALSE(test, tcp_ecn_disabled(tp));
	KUNIT_EXPECT_FALSE(test, tcp_ecn_mode_pending(tp));

	tp->ecn_flags = TCP_ECN_MODE_PENDING;
	KUNIT_EXPECT_TRUE(test, tcp_ecn_mode_any(tp));
	KUNIT_EXPECT_FALSE(test, tcp_ecn_mode_rfc3168(tp));
	KUNIT_EXPECT_FALSE(test, tcp_ecn_mode_accecn(tp));
	KUNIT_EXPECT_FALSE(test, tcp_ecn_disabled(tp));
	KUNIT_EXPECT_TRUE(test, tcp_ecn_mode_pending(tp));

	tp->ecn_flags = TCP_ECN_MODE_RFC3168 | TCP_ECN_QUEUE_CWR |
			TCP_ECN_DEMAND_CWR | TCP_ECN_SEEN;
	KUNIT_EXPECT_TRUE(test, tcp_ecn_mode_rfc3168(tp));
	KUNIT_EXPECT_FALSE(test, tcp_ecn_mode_pending(tp));
}

static void tcp_option_test_half_window(struct kunit *test)
{
	struct tcp_sock *tp = tcp_option_test_alloc(test);

	KUNIT_ASSERT_NOT_NULL(test, tp);
	tcp_option_test_init(tp);

	tp->max_window = TCP_MSS_DEFAULT;
	KUNIT_EXPECT_EQ(test, TCP_MSS_DEFAULT, tcp_bound_to_half_wnd(tp, 900));

	tp->max_window = 2000;
	KUNIT_EXPECT_EQ(test, 1000, tcp_bound_to_half_wnd(tp, 1500));
	KUNIT_EXPECT_EQ(test, 900, tcp_bound_to_half_wnd(tp, 900));
	KUNIT_EXPECT_EQ(test, 1000, tcp_bound_to_half_wnd(tp, 1000));

	tp->max_window = 0;
	KUNIT_EXPECT_EQ(test, 1500, tcp_bound_to_half_wnd(tp, 1500));

	tp->max_window = TCP_MSS_DEFAULT + 1;
	KUNIT_EXPECT_EQ(test, 268, tcp_bound_to_half_wnd(tp, 1500));
}

static void tcp_option_test_rto_selection(struct kunit *test)
{
#ifdef CONFIG_RUST_TCP_OPTION_CONGESTION_STATE
	struct tcp_option_congestion_dst_rto_min state;
#endif
	u32 metrics[RTAX_MAX] = {};
	struct dst_entry dst = {};
	struct tcp_sock *tp = tcp_option_test_alloc(test);
	struct sock *sk;
	u32 stored_min;

	KUNIT_ASSERT_NOT_NULL(test, tp);
	tcp_option_test_init(tp);
	sk = tcp_option_test_sk(tp);
	stored_min = tp->inet_conn.icsk_rto_min;

	KUNIT_EXPECT_EQ(test, tp->inet_conn.icsk_rto_max, tcp_rto_max(sk));
	KUNIT_EXPECT_EQ(test, stored_min, tcp_option_test_rto_min(sk));

	dst_init_metrics(&dst, metrics, true);
	metrics[RTAX_RTO_MIN - 1] = 123;
	rcu_assign_pointer(sk->sk_dst_cache, &dst);
	rcu_read_lock();
	KUNIT_EXPECT_EQ(test, stored_min, tcp_option_test_rto_min(sk));

	metrics[RTAX_LOCK - 1] = 1U << RTAX_RTO_MIN;
#ifdef CONFIG_RUST_TCP_OPTION_CONGESTION_STATE
	state = rust_helper_tcp_option_congestion_dst_rto_min(sk);
	KUNIT_EXPECT_TRUE(test, state.rto_min_locked);
	KUNIT_EXPECT_EQ(test, msecs_to_jiffies(123), state.rto_min);
#endif
	KUNIT_EXPECT_EQ(test, msecs_to_jiffies(123),
			tcp_option_test_rto_min(sk));
	rcu_read_unlock();

	RCU_INIT_POINTER(sk->sk_dst_cache, NULL);
}

#ifdef CONFIG_RUST_TCP_OPTION_CONGESTION_STATE
static void tcp_option_test_failure_recovery(struct kunit *test)
{
	struct tcp_sock *tp = tcp_option_test_alloc(test);

	KUNIT_ASSERT_NOT_NULL(test, tp);
	tcp_option_test_init(tp);
	tp->ecn_flags = TCP_ECN_MODE_RFC3168;
	rust_tcp_option_congestion_test_reset();

	TCP_OPTION_TEST_FAIL(MODE_ANY);
	KUNIT_EXPECT_FALSE(test, tcp_ecn_mode_any(tp));
	KUNIT_EXPECT_TRUE(test, tcp_ecn_mode_any(tp));

	TCP_OPTION_TEST_FAIL(MODE_RFC3168);
	KUNIT_EXPECT_FALSE(test, tcp_ecn_mode_rfc3168(tp));
	KUNIT_EXPECT_TRUE(test, tcp_ecn_mode_rfc3168(tp));

	tp->ecn_flags = TCP_ECN_MODE_ACCECN;
	TCP_OPTION_TEST_FAIL(MODE_ACCECN);
	KUNIT_EXPECT_FALSE(test, tcp_ecn_mode_accecn(tp));
	KUNIT_EXPECT_TRUE(test, tcp_ecn_mode_accecn(tp));

	tp->ecn_flags = 0;
	TCP_OPTION_TEST_FAIL(DISABLED);
	KUNIT_EXPECT_TRUE(test, tcp_ecn_disabled(tp));
	KUNIT_EXPECT_TRUE(test, tcp_ecn_disabled(tp));

	tp->ecn_flags = TCP_ECN_MODE_PENDING;
	TCP_OPTION_TEST_FAIL(MODE_PENDING);
	KUNIT_EXPECT_FALSE(test, tcp_ecn_mode_pending(tp));
	KUNIT_EXPECT_TRUE(test, tcp_ecn_mode_pending(tp));

	TCP_OPTION_TEST_FAIL(HALF_WND);
	KUNIT_EXPECT_EQ(test, 1500, tcp_bound_to_half_wnd(tp, 1500));
	KUNIT_EXPECT_EQ(test, 1000, tcp_bound_to_half_wnd(tp, 1500));

	TCP_OPTION_TEST_FAIL(RTO_MAX);
	KUNIT_EXPECT_EQ(test, 0, tcp_rto_max(tcp_option_test_sk(tp)));
	KUNIT_EXPECT_EQ(test, 2 * HZ, tcp_rto_max(tcp_option_test_sk(tp)));

	TCP_OPTION_TEST_FAIL(RTO_MIN);
	KUNIT_EXPECT_EQ(test, 0,
			tcp_option_test_rto_min(tcp_option_test_sk(tp)));
	KUNIT_EXPECT_EQ(test, HZ / 10,
			tcp_option_test_rto_min(tcp_option_test_sk(tp)));

	KUNIT_EXPECT_EQ(test, 8,
			rust_tcp_option_congestion_test_failure_count());
}
#endif

static int tcp_option_test_worker(void *data)
{
	struct tcp_option_test_context *context = data;
	unsigned int count = 0;

	complete(&context->started);
	while (!atomic_read(&context->stop)) {
		struct sock *sk;

		tcp_option_test_init(context->tp);
		context->tp->ecn_flags = count & 1 ? TCP_ECN_MODE_RFC3168 :
						     TCP_ECN_MODE_ACCECN;
		sk = tcp_option_test_sk(context->tp);

		if (!tcp_ecn_mode_any(context->tp) ||
		    tcp_ecn_disabled(context->tp))
			atomic_inc(&context->errors);
		if (!tcp_ecn_mode_rfc3168(context->tp) &&
		    !tcp_ecn_mode_accecn(context->tp))
			atomic_inc(&context->errors);
		if (tcp_bound_to_half_wnd(context->tp, 1500) != 1000)
			atomic_inc(&context->errors);
		if (tcp_rto_max(sk) != 2 * HZ ||
		    tcp_option_test_rto_min(sk) != HZ / 10)
			atomic_inc(&context->errors);

		count++;
		atomic_set(&context->iterations, count);
		if (!(count & 63))
			cond_resched();
	}

	complete(&context->done);
	return 0;
}

static void tcp_option_test_concurrent(struct kunit *test)
{
	struct tcp_option_test_context contexts[TCP_OPTION_TEST_WORKERS] = {};
	struct task_struct *tasks[TCP_OPTION_TEST_WORKERS] = {};
	unsigned int index;
	unsigned long timeout;
	bool timed_out = false;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}
	timeout = msecs_to_jiffies(TCP_OPTION_TEST_TIMEOUT_MS);

	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		contexts[index].tp = tcp_option_test_alloc(test);
		KUNIT_ASSERT_NOT_NULL(test, contexts[index].tp);
		atomic_set(&contexts[index].stop, 0);
		atomic_set(&contexts[index].iterations, 0);
		atomic_set(&contexts[index].errors, 0);
		init_completion(&contexts[index].started);
		init_completion(&contexts[index].done);
		tasks[index] = kthread_run(tcp_option_test_worker,
					   &contexts[index],
					   "tcp-option-worker-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		if (!wait_for_completion_timeout(&contexts[index].started,
						 timeout))
			timed_out = true;
	}
	while (true) {
		bool complete = true;

		for (index = 0; index < ARRAY_SIZE(contexts); index++)
			complete &= atomic_read(&contexts[index].iterations) >=
				    TCP_OPTION_TEST_ITERATIONS;
		if (complete)
			break;
		if (msleep_interruptible(1))
			break;
	}
	for (index = 0; index < ARRAY_SIZE(contexts); index++)
		atomic_set(&contexts[index].stop, 1);
	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		if (!wait_for_completion_timeout(&contexts[index].done,
						 timeout))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_GE(test, atomic_read(&contexts[index].iterations),
				TCP_OPTION_TEST_ITERATIONS);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&contexts[index].errors));
	}

	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case tcp_option_test_cases[] = {
	KUNIT_CASE(tcp_option_test_ecn_modes),
	KUNIT_CASE(tcp_option_test_half_window),
	KUNIT_CASE(tcp_option_test_rto_selection),
#ifdef CONFIG_RUST_TCP_OPTION_CONGESTION_STATE
	KUNIT_CASE(tcp_option_test_failure_recovery),
#endif
	KUNIT_CASE(tcp_option_test_concurrent),
	{}
};

static struct kunit_suite tcp_option_test_suite = {
	.name = "tcp_option_congestion_state",
	.test_cases = tcp_option_test_cases,
};

kunit_test_suite(tcp_option_test_suite);

MODULE_DESCRIPTION("KUnit tests for TCP option and congestion state");
MODULE_LICENSE("GPL");
