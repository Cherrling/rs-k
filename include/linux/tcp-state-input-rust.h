/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for the native Rust TCP state-input state machine.
 */

#ifndef _LINUX_TCP_STATE_INPUT_RUST_H
#define _LINUX_TCP_STATE_INPUT_RUST_H

#include <linux/skbuff.h>
#include <linux/types.h>
#include <net/tcp.h>

#define RUST_TCP_STATE_EVENT_SNAPSHOT 0
#define RUST_TCP_STATE_EVENT_CLOSE 1
#define RUST_TCP_STATE_EVENT_LISTEN 2
#define RUST_TCP_STATE_EVENT_SYN_SENT 3
#define RUST_TCP_STATE_EVENT_FASTOPEN 4
#define RUST_TCP_STATE_EVENT_VALIDATE 5
#define RUST_TCP_STATE_EVENT_ACK 6
#define RUST_TCP_STATE_EVENT_SYN_RECV 7
#define RUST_TCP_STATE_EVENT_FIN_WAIT1 8
#define RUST_TCP_STATE_EVENT_CLOSING 9
#define RUST_TCP_STATE_EVENT_LAST_ACK 10
#define RUST_TCP_STATE_EVENT_URG 11
#define RUST_TCP_STATE_EVENT_DATA 12
#define RUST_TCP_STATE_EVENT_QUEUED 13
#define RUST_TCP_STATE_EVENT_DROP 14
#define RUST_TCP_STATE_EVENT_CONSUME 15
#define RUST_TCP_STATE_EVENT_READY 16
#define RUST_TCP_STATE_EVENT_MAX 17

#define RUST_TCP_STATE_FAIL_STATE 1
#define RUST_TCP_STATE_FAIL_DATA 2

#ifdef CONFIG_RUST_TCP_STATE_INPUT

struct rust_tcp_state_packet {
	u32 state;
	u32 seq;
	u32 end_seq;
	u32 ack_seq;
	u32 snd_una;
	u32 snd_nxt;
	u32 write_seq;
	u32 rcv_nxt;
	u32 shutdown;
	int linger2;
	bool ack;
	bool rst;
	bool syn;
	bool fin;
	bool has_fastopen_req;
	bool srtt_zero;
	bool timestamp_ok;
	bool has_socket;
	bool has_cong_control;
	bool accecn;
	bool sock_dead;
	bool syn_fastopen;
	bool is_mptcp;
};

void rust_helper_tcp_state_snapshot(struct sock *sk, struct sk_buff *skb,
				    struct rust_tcp_state_packet *packet);
unsigned int rust_helper_tcp_state_current_state(struct sock *sk);
void rust_helper_tcp_state_prepare(struct sock *sk);
void rust_helper_tcp_state_listen_syn(struct sock *sk, struct sk_buff *skb);
int rust_helper_tcp_state_synsent(struct sock *sk, struct sk_buff *skb);
bool rust_helper_tcp_state_fastopen(struct sock *sk, struct sk_buff *skb,
				    unsigned int *reason);
bool rust_helper_tcp_state_validate(struct sock *sk, struct sk_buff *skb);
unsigned int rust_helper_tcp_state_ack(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_state_challenge_ack(struct sock *sk);
void rust_helper_tcp_state_delivered(struct sock *sk);
void rust_helper_tcp_state_synack_rtt(struct sock *sk);
void rust_helper_tcp_state_adjust_advmss(struct sock *sk);
void rust_helper_tcp_state_fastopen_synrecv(struct sock *sk);
void rust_helper_tcp_state_init_passive(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_state_ao_established(struct sock *sk);
void rust_helper_tcp_state_barrier(void);
void rust_helper_tcp_state_set_state(struct sock *sk, unsigned int state);
void rust_helper_tcp_state_changed(struct sock *sk);
void rust_helper_tcp_state_wake_async(struct sock *sk);
void rust_helper_tcp_state_init_established(struct sock *sk,
					    struct sk_buff *skb);
void rust_helper_tcp_state_update_pacing(struct sock *sk);
void rust_helper_tcp_state_set_lsndtime(struct sock *sk);
void rust_helper_tcp_state_init_rcv_mss(struct sock *sk);
void rust_helper_tcp_state_accecn_third_ack(struct sock *sk,
					    struct sk_buff *skb);
void rust_helper_tcp_state_fast_path_on(struct sock *sk);
void rust_helper_tcp_state_shutdown_send(struct sock *sk);
void rust_helper_tcp_state_dst_confirm(struct sock *sk);
bool rust_helper_tcp_state_owned_by_user(struct sock *sk);
void rust_helper_tcp_state_done(struct sock *sk);
void rust_helper_tcp_state_abort_data(struct sock *sk);
void rust_helper_tcp_state_fastopen_disable(struct sock *sk);
int rust_helper_tcp_state_fin_time(struct sock *sk);
void rust_helper_tcp_state_reset_keepalive(struct sock *sk,
					   unsigned long timeout);
void rust_helper_tcp_state_time_wait(struct sock *sk, unsigned int state,
				     int timeout);
void rust_helper_tcp_state_update_metrics(struct sock *sk);
void rust_helper_tcp_state_urg(struct sock *sk, struct sk_buff *skb);
bool rust_helper_tcp_state_mptcp_options(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_state_reset(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_state_data_queue(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_state_data_snd_check(struct sock *sk);
void rust_helper_tcp_state_ack_snd_check(struct sock *sk);
void rust_helper_tcp_state_consume(struct sk_buff *skb);
void rust_helper_tcp_state_drop(struct sock *sk, struct sk_buff *skb,
				unsigned int reason);

#ifdef CONFIG_TCP_STATE_INPUT_KUNIT_TEST

bool rust_helper_tcp_state_test_failure(unsigned int stage);
void rust_tcp_state_test_fail_next(unsigned int stage);
void rust_tcp_state_test_reset(void);
unsigned int rust_tcp_state_test_failure_count(void);
void rust_helper_tcp_state_test_event(unsigned int event);
unsigned int rust_tcp_state_test_event_count(unsigned int event);
void rust_helper_tcp_state_test_reason(unsigned int reason);
unsigned int rust_tcp_state_test_last_reason(void);

#endif /* CONFIG_TCP_STATE_INPUT_KUNIT_TEST */

#endif /* CONFIG_RUST_TCP_STATE_INPUT */

#endif /* _LINUX_TCP_STATE_INPUT_RUST_H */
