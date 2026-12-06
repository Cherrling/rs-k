// SPDX-License-Identifier: GPL-2.0-only

#include <linux/sched.h>
#include <linux/tcp-option-congestion-state-rust.h>
#include <net/tcp.h>

#define TCP_OPTION_TEST_EVENT_ECN_FLAGS \
	RUST_TCP_OPTION_CONGESTION_STATE_TEST_EVENT_ECN_FLAGS
#define TCP_OPTION_TEST_EVENT_MAX_WINDOW \
	RUST_TCP_OPTION_CONGESTION_STATE_TEST_EVENT_MAX_WINDOW
#define TCP_OPTION_TEST_EVENT_HEADER_LEN \
	RUST_TCP_OPTION_CONGESTION_STATE_TEST_EVENT_HEADER_LEN
#define TCP_OPTION_TEST_EVENT_RTO_MAX \
	RUST_TCP_OPTION_CONGESTION_STATE_TEST_EVENT_RTO_MAX
#define TCP_OPTION_TEST_EVENT_RTO_MIN \
	RUST_TCP_OPTION_CONGESTION_STATE_TEST_EVENT_RTO_MIN
#define TCP_OPTION_TEST_EVENT_DST_LOOKUP \
	RUST_TCP_OPTION_CONGESTION_STATE_TEST_EVENT_DST_LOOKUP
#define TCP_OPTION_TEST_EVENT_DST_LOCKED \
	RUST_TCP_OPTION_CONGESTION_STATE_TEST_EVENT_DST_LOCKED
#ifdef CONFIG_TCP_OPTION_CONGESTION_STATE_KUNIT_TEST
static struct task_struct *rust_tcp_option_congestion_test_owner;
static unsigned int rust_tcp_option_congestion_test_failures;
static unsigned int rust_tcp_option_congestion_test_failure_count_value;
static unsigned int rust_tcp_option_congestion_test_events[8];
static unsigned int rust_tcp_option_congestion_test_event_count_value;

static bool rust_tcp_option_congestion_test_active(void)
{
	return READ_ONCE(rust_tcp_option_congestion_test_owner) == current;
}

void rust_tcp_option_congestion_test_record_event(unsigned int event)
{
	unsigned int index;

	if (!rust_tcp_option_congestion_test_active())
		return;

	index = READ_ONCE(rust_tcp_option_congestion_test_event_count_value);
	if (index < ARRAY_SIZE(rust_tcp_option_congestion_test_events))
		WRITE_ONCE(rust_tcp_option_congestion_test_events[index],
			   event);
	WRITE_ONCE(rust_tcp_option_congestion_test_event_count_value,
		   index + 1);
}

#define TCP_OPTION_TEST_RECORD_EVENT(event) \
	rust_tcp_option_congestion_test_record_event(event)
#else
#define TCP_OPTION_TEST_RECORD_EVENT(event) ((void)(event))
#endif

__rust_helper u8
rust_helper_tcp_option_congestion_ecn_flags(const struct tcp_sock *tp)
{
	TCP_OPTION_TEST_RECORD_EVENT(TCP_OPTION_TEST_EVENT_ECN_FLAGS);
	return READ_ONCE(tp->ecn_flags);
}

__rust_helper u32
rust_helper_tcp_option_congestion_max_window(const struct tcp_sock *tp)
{
	TCP_OPTION_TEST_RECORD_EVENT(TCP_OPTION_TEST_EVENT_MAX_WINDOW);
	return READ_ONCE(tp->max_window);
}

__rust_helper u16
rust_helper_tcp_option_congestion_header_len(const struct tcp_sock *tp)
{
	TCP_OPTION_TEST_RECORD_EVENT(TCP_OPTION_TEST_EVENT_HEADER_LEN);
	return tp->tcp_header_len;
}

__rust_helper u32
rust_helper_tcp_option_congestion_rto_max(const struct sock *sk)
{
	TCP_OPTION_TEST_RECORD_EVENT(TCP_OPTION_TEST_EVENT_RTO_MAX);
	return READ_ONCE(inet_csk(sk)->icsk_rto_max);
}

__rust_helper u32
rust_helper_tcp_option_congestion_rto_min(const struct sock *sk)
{
	TCP_OPTION_TEST_RECORD_EVENT(TCP_OPTION_TEST_EVENT_RTO_MIN);
	return READ_ONCE(inet_csk(sk)->icsk_rto_min);
}

__rust_helper struct tcp_option_congestion_dst_rto_min
rust_helper_tcp_option_congestion_dst_rto_min(const struct sock *sk)
{
	struct tcp_option_congestion_dst_rto_min result = {};
	const struct dst_entry *dst = __sk_dst_get(sk);

	TCP_OPTION_TEST_RECORD_EVENT(TCP_OPTION_TEST_EVENT_DST_LOOKUP);
	if (!dst || !dst_metric_locked(dst, RTAX_RTO_MIN))
		return result;

	TCP_OPTION_TEST_RECORD_EVENT(TCP_OPTION_TEST_EVENT_DST_LOCKED);
	result.rto_min_locked = true;
	result.rto_min = dst_metric_rtt(dst, RTAX_RTO_MIN);
	return result;
}

#ifdef CONFIG_TCP_OPTION_CONGESTION_STATE_KUNIT_TEST
bool rust_helper_tcp_option_congestion_test_failure(unsigned int stage)
{
	if (READ_ONCE(rust_tcp_option_congestion_test_owner) != current ||
	    READ_ONCE(rust_tcp_option_congestion_test_failures) != stage)
		return false;

	WRITE_ONCE(rust_tcp_option_congestion_test_failures, 0);
	rust_tcp_option_congestion_test_failure_count_value++;
	return true;
}

void rust_tcp_option_congestion_test_fail_next(unsigned int stage)
{
	WRITE_ONCE(rust_tcp_option_congestion_test_failures, stage);
	WRITE_ONCE(rust_tcp_option_congestion_test_owner, current);
}

void rust_tcp_option_congestion_test_reset(void)
{
	WRITE_ONCE(rust_tcp_option_congestion_test_failures, 0);
	rust_tcp_option_congestion_test_failure_count_value = 0;
	rust_tcp_option_congestion_test_event_count_value = 0;
	WRITE_ONCE(rust_tcp_option_congestion_test_owner, current);
}

unsigned int rust_tcp_option_congestion_test_failure_count(void)
{
	return READ_ONCE(rust_tcp_option_congestion_test_failure_count_value);
}

unsigned int rust_tcp_option_congestion_test_event_count(void)
{
	return READ_ONCE(rust_tcp_option_congestion_test_event_count_value);
}

unsigned int rust_tcp_option_congestion_test_event(unsigned int index)
{
	if (index >= ARRAY_SIZE(rust_tcp_option_congestion_test_events))
		return 0;

	return READ_ONCE(rust_tcp_option_congestion_test_events[index]);
}
#endif
