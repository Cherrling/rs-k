/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for the native Rust TCP established-input state machine.
 */

#ifndef _LINUX_TCP_ESTABLISHED_INPUT_RUST_H
#define _LINUX_TCP_ESTABLISHED_INPUT_RUST_H

#include <linux/skbuff.h>
#include <linux/types.h>
#include <net/tcp.h>

#define RUST_TCP_ESTABLISHED_FLAG_DATA 0x01
#define RUST_TCP_ESTABLISHED_FLAG_SLOWPATH 0x100
#define RUST_TCP_ESTABLISHED_FLAG_UPDATE_TS_RECENT 0x4000
#define RUST_TCP_ESTABLISHED_EVENT_PREDICTED 0
#define RUST_TCP_ESTABLISHED_EVENT_FAST_ACK 1
#define RUST_TCP_ESTABLISHED_EVENT_FAST_DATA 2
#define RUST_TCP_ESTABLISHED_EVENT_SLOW 3
#define RUST_TCP_ESTABLISHED_EVENT_VALIDATE 4
#define RUST_TCP_ESTABLISHED_EVENT_WINDOW 5
#define RUST_TCP_ESTABLISHED_EVENT_MEMORY 6
#define RUST_TCP_ESTABLISHED_EVENT_ACK 7
#define RUST_TCP_ESTABLISHED_EVENT_DATA 8
#define RUST_TCP_ESTABLISHED_EVENT_CHECKSUM 9
#define RUST_TCP_ESTABLISHED_EVENT_DROP 10
#define RUST_TCP_ESTABLISHED_EVENT_TS_RECENT 11
#define RUST_TCP_ESTABLISHED_EVENT_RTT 12
#define RUST_TCP_ESTABLISHED_EVENT_URG 13
#define RUST_TCP_ESTABLISHED_EVENT_READY 14
#define RUST_TCP_ESTABLISHED_EVENT_MAX 15

#define RUST_TCP_ESTABLISHED_FAIL_FAST 1
#define RUST_TCP_ESTABLISHED_FAIL_DATA 2
#define RUST_TCP_ESTABLISHED_FAIL_SLOW 3

#ifdef CONFIG_RUST_TCP_ESTABLISHED_INPUT

struct rust_tcp_established_packet {
	u32 flag_word;
	u32 pred_flags;
	u32 seq;
	u32 end_seq;
	u32 ack_seq;
	u32 snd_una;
	u32 snd_nxt;
	u32 rcv_nxt;
	u32 rcv_wup;
	u32 receive_window;
	unsigned int len;
	int truesize;
	int forward_alloc;
	int tcp_header_len;
	int timestamp_header_len;
	unsigned int doff;
	bool acceptable_flags;
	bool cached_rx_dst;
};

void rust_helper_tcp_est_prepare(struct sock *sk, struct sk_buff *skb,
				 struct rust_tcp_established_packet *packet);
void rust_helper_tcp_established_rx_dst_set(struct sock *sk,
					    struct sk_buff *skb);
bool rust_helper_tcp_established_parse_timestamp(struct sock *sk,
						 struct sk_buff *skb,
						 s32 *delta);
bool rust_helper_tcp_established_checksum(struct sk_buff *skb);
int rust_helper_tcp_established_replace_timestamp(struct sock *sk, s32 delta);
void rust_helper_tcp_established_ecn(struct sock *sk, struct sk_buff *skb,
				     unsigned int payload);
void rust_helper_tcp_established_ecn_payload(struct sock *sk,
					     struct sk_buff *skb);
void rust_helper_tcp_established_rtt(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_established_hit_stat(struct sock *sk);
void rust_helper_tcp_established_free(struct sk_buff *skb);
void rust_helper_tcp_established_cleanup(struct sk_buff *skb);
bool rust_helper_tcp_established_pull(struct sk_buff *skb, unsigned int len);
bool rust_helper_tcp_established_queue(struct sock *sk, struct sk_buff *skb,
				       bool *fragstolen);
void rust_helper_tcp_established_event_data(struct sock *sk,
					    struct sk_buff *skb);
void rust_helper_tcp_established_data_snd_check(struct sock *sk);
bool rust_helper_tcp_established_ack_scheduled(struct sock *sk);
void rust_helper_tcp_established_update_wl(struct sock *sk, u32 seq);
void rust_helper_tcp_established_ack_snd_check(struct sock *sk);
void rust_helper_tcp_established_fast_ack_snd_check(struct sock *sk);
void rust_helper_tcp_established_partial_free(struct sk_buff *skb,
					      bool fragstolen);
void rust_helper_tcp_established_data_ready(struct sock *sk);
void rust_helper_tcp_established_save_rtt_tsecr(struct sock *sk);
int rust_helper_tcp_established_ack(struct sock *sk, struct sk_buff *skb,
				    int flag);
bool rust_helper_tcp_established_validate(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_established_urg(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_established_data_queue(struct sock *sk,
					    struct sk_buff *skb);
void rust_helper_tcp_established_input_error(struct sock *sk);
void rust_helper_tcp_established_checksum_error(struct sock *sk,
						struct sk_buff *skb);
void rust_helper_tcp_established_drop(struct sock *sk, struct sk_buff *skb,
				      unsigned int reason);

#ifdef CONFIG_TCP_ESTABLISHED_INPUT_KUNIT_TEST

bool rust_helper_tcp_established_test_failure(unsigned int stage);
void rust_tcp_established_test_fail_next(unsigned int stage);
void rust_tcp_established_test_reset(void);
unsigned int rust_tcp_established_test_failure_count(void);
void rust_helper_tcp_established_test_event(unsigned int event);
unsigned int rust_tcp_established_test_event_count(unsigned int event);
void rust_helper_tcp_established_test_reason(unsigned int reason);
unsigned int rust_tcp_established_test_last_reason(void);

#endif /* CONFIG_TCP_ESTABLISHED_INPUT_KUNIT_TEST */

#endif /* CONFIG_RUST_TCP_ESTABLISHED_INPUT */

#endif /* _LINUX_TCP_ESTABLISHED_INPUT_RUST_H */
