/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Helpers for native Rust TCP loss detection and recovery state.
 */

#ifndef _LINUX_TCP_LOSS_RECOVERY_STATE_RUST_H
#define _LINUX_TCP_LOSS_RECOVERY_STATE_RUST_H

#include <linux/skbuff.h>
#include <linux/types.h>
#include <net/inet_connection_sock.h>
#include <net/tcp.h>

#define RUST_TCP_LOSS_STAGE_COUNT 32

#define RUST_TCP_LOSS_STAGE_CLEAR_ENTRY 0

#define RUST_TCP_LOSS_STAGE_MARK_ENTRY 1
#define RUST_TCP_LOSS_STAGE_MARK_ACKED 2
#define RUST_TCP_LOSS_STAGE_MARK_HINT 3
#define RUST_TCP_LOSS_STAGE_MARK_RETRANS 4
#define RUST_TCP_LOSS_STAGE_MARK_NEW 5
#define RUST_TCP_LOSS_STAGE_MARK_STAT 6

#define RUST_TCP_LOSS_STAGE_RACK_TIMEOUT_ENTRY 7

#define RUST_TCP_LOSS_STAGE_RACK_MARK_ENTRY 8
#define RUST_TCP_LOSS_STAGE_RACK_MARK_ADVANCED 9
#define RUST_TCP_LOSS_STAGE_RACK_DETECT_ENTRY 10
#define RUST_TCP_LOSS_STAGE_RACK_DETECT_PACKET 11
#define RUST_TCP_LOSS_STAGE_RACK_DETECT_LOST 12
#define RUST_TCP_LOSS_STAGE_RACK_DETECT_TIMER 13

#define RUST_TCP_LOSS_STAGE_RACK_REO_ENTRY 14
#define RUST_TCP_LOSS_STAGE_RACK_REO_PENDING 15
#define RUST_TCP_LOSS_STAGE_RACK_REO_DETECT 16
#define RUST_TCP_LOSS_STAGE_RACK_REO_RECOVER 17
#define RUST_TCP_LOSS_STAGE_RACK_REO_REDUCE 18
#define RUST_TCP_LOSS_STAGE_RACK_REO_XMIT 19
#define RUST_TCP_LOSS_STAGE_RACK_REO_REARM 20

#define RUST_TCP_LOSS_STAGE_NEWRENO_ENTRY 21
#define RUST_TCP_LOSS_STAGE_NEWRENO_CONDITION 22
#define RUST_TCP_LOSS_STAGE_NEWRENO_HEAD 23
#define RUST_TCP_LOSS_STAGE_NEWRENO_FRAGMENT 24
#define RUST_TCP_LOSS_STAGE_NEWRENO_MARK 25

#define RUST_TCP_LOSS_STAGE_RECOVERY_ENTRY 26
#define RUST_TCP_LOSS_STAGE_RECOVERY_CLEANUP 27
#define RUST_TCP_LOSS_STAGE_RECOVERY_STAT 28
#define RUST_TCP_LOSS_STAGE_RECOVERY_UNDO 29
#define RUST_TCP_LOSS_STAGE_RECOVERY_REDUCE 30
#define RUST_TCP_LOSS_STAGE_RECOVERY_STATE 31

#ifdef CONFIG_RUST_TCP_LOSS_RECOVERY_STATE

struct tcp_sock *rust_helper_tcp_loss_tp(struct sock *sk);
u8 rust_helper_tcp_loss_ca_state(const struct sock *sk);
void rust_helper_tcp_loss_set_ca_state(struct sock *sk, u8 state);
bool rust_helper_tcp_loss_is_reno(const struct tcp_sock *tp);
u32 rust_helper_tcp_loss_get_reord_seen(const struct tcp_sock *tp);
u32 rust_helper_tcp_loss_get_sacked_out(const struct tcp_sock *tp);
void rust_helper_tcp_loss_set_sacked_out(struct tcp_sock *tp, u32 value);
u32 rust_helper_tcp_loss_get_reordering(const struct tcp_sock *tp);
u8 rust_helper_tcp_loss_get_rack_reo_wnd_steps(const struct tcp_sock *tp);
u32 rust_helper_tcp_loss_get_srtt_us(const struct tcp_sock *tp);
struct sk_buff *
rust_helper_tcp_loss_get_retransmit_hint(const struct tcp_sock *tp);
void rust_helper_tcp_loss_set_retransmit_hint(struct tcp_sock *tp,
					      struct sk_buff *skb);
u32 rust_helper_tcp_loss_get_retrans_out(const struct tcp_sock *tp);
void rust_helper_tcp_loss_set_retrans_out(struct tcp_sock *tp, u32 value);
u32 rust_helper_tcp_loss_get_lost_out(const struct tcp_sock *tp);
void rust_helper_tcp_loss_set_lost_out(struct tcp_sock *tp, u32 value);
u32 rust_helper_tcp_loss_get_lost(const struct tcp_sock *tp);
void rust_helper_tcp_loss_set_lost(struct tcp_sock *tp, u32 value);
void rust_helper_tcp_loss_set_undo_marker(struct tcp_sock *tp, u32 value);
void rust_helper_tcp_loss_set_undo_retrans(struct tcp_sock *tp, int value);
void rust_helper_tcp_loss_set_rto_stamp(struct tcp_sock *tp, u32 value);
void rust_helper_tcp_loss_set_total_rto(struct tcp_sock *tp, u16 value);
void rust_helper_tcp_loss_set_total_rto_recoveries(struct tcp_sock *tp,
						   u16 value);
void rust_helper_tcp_loss_set_total_rto_time(struct tcp_sock *tp, u32 value);
u64 rust_helper_tcp_loss_get_tcp_mstamp(const struct tcp_sock *tp);
u32 rust_helper_tcp_loss_get_rack_rtt_us(const struct tcp_sock *tp);
u64 rust_helper_tcp_loss_get_rack_mstamp(const struct tcp_sock *tp);
u32 rust_helper_tcp_loss_get_rack_end_seq(const struct tcp_sock *tp);
u32 rust_helper_tcp_loss_get_snd_una(const struct tcp_sock *tp);
u32 rust_helper_tcp_loss_get_tlp_high_seq(const struct tcp_sock *tp);
void rust_helper_tcp_loss_set_tlp_high_seq(struct tcp_sock *tp, u32 value);
void rust_helper_tcp_loss_set_high_seq(struct tcp_sock *tp, u32 value);
u32 rust_helper_tcp_loss_get_snd_nxt(const struct tcp_sock *tp);
void rust_helper_tcp_loss_set_snd_cwnd_cnt(struct tcp_sock *tp, u32 value);
void rust_helper_tcp_loss_set_prior_cwnd(struct tcp_sock *tp, u32 value);
u32 rust_helper_tcp_loss_get_snd_cwnd(const struct tcp_sock *tp);
void rust_helper_tcp_loss_set_prr_delivered(struct tcp_sock *tp, u32 value);
void rust_helper_tcp_loss_set_prr_out(struct tcp_sock *tp, u32 value);
void rust_helper_tcp_loss_set_snd_ssthresh(struct tcp_sock *tp, u32 value);
void rust_helper_tcp_loss_set_retrans_stamp(struct tcp_sock *tp, u32 value);
void rust_helper_tcp_loss_set_prior_ssthresh(struct tcp_sock *tp, u32 value);
bool rust_helper_tcp_loss_rack_advanced(const struct tcp_sock *tp);
void rust_helper_tcp_loss_set_rack_advanced(struct tcp_sock *tp, bool advanced);
bool rust_helper_tcp_loss_dupthresh_disabled(const struct sock *sk);
u32 rust_helper_tcp_loss_min_rtt(const struct tcp_sock *tp);
u64 rust_helper_tcp_loss_skb_timestamp_us(const struct sk_buff *skb);
u32 rust_helper_tcp_loss_skb_seq(const struct sk_buff *skb);
u32 rust_helper_tcp_loss_skb_end_seq(const struct sk_buff *skb);
unsigned int rust_helper_tcp_loss_skb_pcount(const struct sk_buff *skb);
unsigned int rust_helper_tcp_loss_skb_mss(const struct sk_buff *skb);
unsigned int rust_helper_tcp_loss_skb_len(const struct sk_buff *skb);
bool rust_helper_tcp_loss_skb_sacked_acked(const struct sk_buff *skb);
bool rust_helper_tcp_loss_skb_lost(const struct sk_buff *skb);
bool rust_helper_tcp_loss_skb_sacked_retrans(const struct sk_buff *skb);
bool rust_helper_tcp_loss_skb_ever_retrans(const struct sk_buff *skb);
void rust_helper_tcp_loss_skb_set_lost(struct sk_buff *skb);
void rust_helper_tcp_loss_skb_clear_sacked_retrans(struct sk_buff *skb);

struct sk_buff *rust_helper_tcp_loss_tsorted_first(struct tcp_sock *tp);
struct sk_buff *rust_helper_tcp_loss_tsorted_next(struct tcp_sock *tp,
						  struct sk_buff *skb);
void rust_helper_tcp_loss_tsorted_remove(struct sk_buff *skb);
struct sk_buff *rust_helper_tcp_loss_rtx_head(const struct sock *sk);

void rust_helper_tcp_loss_add_lostretrans_stat(struct sock *sk,
					       unsigned int packets);
bool rust_helper_tcp_loss_tlp_pending(const struct tcp_sock *tp);

u32 rust_helper_tcp_loss_current_ssthresh(const struct sock *sk);
u32 rust_helper_tcp_loss_ca_ssthresh(struct sock *sk);
u32 rust_helper_tcp_loss_packets_in_flight(const struct tcp_sock *tp);
bool rust_helper_tcp_loss_in_cwnd_reduction(const struct sock *sk);
bool rust_helper_tcp_loss_ca_cong_control(const struct sock *sk);
void rust_helper_tcp_loss_queue_cwr(struct tcp_sock *tp);
void rust_helper_tcp_loss_cwnd_reduction(struct sock *sk, int newly_acked,
					 int newly_lost, int flag);

void rust_helper_tcp_loss_reset_reo_timer(struct sock *sk, u32 remaining_us);
bool rust_helper_tcp_loss_reo_timer_pending(const struct sock *sk);
void rust_helper_tcp_loss_rearm_rto(struct sock *sk);
void rust_helper_tcp_loss_fragment_newreno(struct sock *sk, struct sk_buff *skb,
					   unsigned int mss);
void rust_helper_tcp_loss_stat_reno_recovery(struct sock *sk);
void rust_helper_tcp_loss_stat_sack_recovery(struct sock *sk);

#ifdef CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST
void rust_tcp_loss_test_reset(void);
void rust_tcp_loss_test_fail_next(unsigned int stage);
int rust_tcp_loss_test_count(unsigned int stage);
int rust_tcp_loss_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_TCP_LOSS_RECOVERY_STATE */

#endif /* _LINUX_TCP_LOSS_RECOVERY_STATE_RUST_H */
