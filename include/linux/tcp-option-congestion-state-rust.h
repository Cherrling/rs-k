/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helper ABI for native Rust TCP option and congestion state.
 */

#ifndef _LINUX_TCP_OPTION_CONGESTION_STATE_RUST_H
#define _LINUX_TCP_OPTION_CONGESTION_STATE_RUST_H

#include <linux/types.h>

struct sock;
struct tcp_sock;

struct tcp_option_congestion_dst_rto_min {
	bool rto_min_locked;
	u32 rto_min;
};

#define RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_MODE_ANY 1
#define RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_MODE_RFC3168 2
#define RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_MODE_ACCECN 3
#define RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_DISABLED 4
#define RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_MODE_PENDING 5
#define RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_HALF_WND 6
#define RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_RTO_MAX 7
#define RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_RTO_MIN 8

#define RUST_TCP_OPTION_CONGESTION_STATE_TEST_EVENT_ECN_FLAGS 1
#define RUST_TCP_OPTION_CONGESTION_STATE_TEST_EVENT_MAX_WINDOW 2
#define RUST_TCP_OPTION_CONGESTION_STATE_TEST_EVENT_HEADER_LEN 3
#define RUST_TCP_OPTION_CONGESTION_STATE_TEST_EVENT_RTO_MAX 4
#define RUST_TCP_OPTION_CONGESTION_STATE_TEST_EVENT_RTO_MIN 5
#define RUST_TCP_OPTION_CONGESTION_STATE_TEST_EVENT_DST_LOOKUP 6
#define RUST_TCP_OPTION_CONGESTION_STATE_TEST_EVENT_DST_LOCKED 7

#ifdef CONFIG_RUST_TCP_OPTION_CONGESTION_STATE

#ifndef MODULE

bool tcp_ecn_mode_any(const struct tcp_sock *tp);
bool tcp_ecn_mode_rfc3168(const struct tcp_sock *tp);
bool tcp_ecn_mode_accecn(const struct tcp_sock *tp);
bool tcp_ecn_disabled(const struct tcp_sock *tp);
bool tcp_ecn_mode_pending(const struct tcp_sock *tp);
int tcp_bound_to_half_wnd(struct tcp_sock *tp, int pktsize);
unsigned int tcp_rto_max(const struct sock *sk);
u32 tcp_rto_min(const struct sock *sk);

#endif /* !MODULE */

u8 rust_helper_tcp_option_congestion_ecn_flags(const struct tcp_sock *tp);
u32 rust_helper_tcp_option_congestion_max_window(const struct tcp_sock *tp);
u16 rust_helper_tcp_option_congestion_header_len(const struct tcp_sock *tp);
u32 rust_helper_tcp_option_congestion_rto_max(const struct sock *sk);
u32 rust_helper_tcp_option_congestion_rto_min(const struct sock *sk);
struct tcp_option_congestion_dst_rto_min
rust_helper_tcp_option_congestion_dst_rto_min(const struct sock *sk);

#ifdef CONFIG_TCP_OPTION_CONGESTION_STATE_KUNIT_TEST

bool rust_helper_tcp_option_congestion_test_failure(unsigned int stage);
void rust_tcp_option_congestion_test_fail_next(unsigned int stage);
void rust_tcp_option_congestion_test_reset(void);
unsigned int rust_tcp_option_congestion_test_failure_count(void);
unsigned int rust_tcp_option_congestion_test_event_count(void);
unsigned int rust_tcp_option_congestion_test_event(unsigned int index);

#endif

#endif /* CONFIG_RUST_TCP_OPTION_CONGESTION_STATE */

#endif /* _LINUX_TCP_OPTION_CONGESTION_STATE_RUST_H */
