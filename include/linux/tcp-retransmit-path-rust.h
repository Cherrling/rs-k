/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Internal helpers and transition points for native Rust TCP retransmission.
 */

#ifndef _LINUX_TCP_RETRANSMIT_PATH_RUST_H
#define _LINUX_TCP_RETRANSMIT_PATH_RUST_H

#include <linux/skbuff.h>
#include <linux/types.h>
#include <net/tcp.h>

#ifdef CONFIG_RUST_TCP_RETRANSMIT_PATH

#define RUST_TCP_RETRANSMIT_STAGE_COUNT 71

/* Single-skb retransmission transition points. */
#define RUST_TCP_RETRANSMIT_INTERNAL_ENTRY 0
#define RUST_TCP_RETRANSMIT_PROBE_PENDING 1
#define RUST_TCP_RETRANSMIT_PROBE_CLEAR 2
#define RUST_TCP_RETRANSMIT_HOST_QUEUE 3
#define RUST_TCP_RETRANSMIT_HOST_BUSY 4
#define RUST_TCP_RETRANSMIT_START_SEQ 5
#define RUST_TCP_RETRANSMIT_SYN_STRIP 6
#define RUST_TCP_RETRANSMIT_BAD_ACK_WARN 7
#define RUST_TCP_RETRANSMIT_BAD_ACK 8
#define RUST_TCP_RETRANSMIT_TRIM_HEAD 9
#define RUST_TCP_RETRANSMIT_TRIM_ERROR 10
#define RUST_TCP_RETRANSMIT_REBUILD_HEADER 11
#define RUST_TCP_RETRANSMIT_REBUILD_ERROR 12
#define RUST_TCP_RETRANSMIT_CURRENT_MSS 13
#define RUST_TCP_RETRANSMIT_WINDOW_END 14
#define RUST_TCP_RETRANSMIT_WINDOW_STOP 15
#define RUST_TCP_RETRANSMIT_WINDOW_PROBE 16
#define RUST_TCP_RETRANSMIT_LENGTH 17
#define RUST_TCP_RETRANSMIT_WINDOW_CAP 18
#define RUST_TCP_RETRANSMIT_WINDOW_ROUND 19
#define RUST_TCP_RETRANSMIT_FRAGMENT_CHECK 20
#define RUST_TCP_RETRANSMIT_FRAGMENT 21
#define RUST_TCP_RETRANSMIT_FRAGMENT_ERROR 22
#define RUST_TCP_RETRANSMIT_UNCLONE 23
#define RUST_TCP_RETRANSMIT_UNCLONE_ERROR 24
#define RUST_TCP_RETRANSMIT_RESEGMENT 25
#define RUST_TCP_RETRANSMIT_COLLAPSE_CHECK 26
#define RUST_TCP_RETRANSMIT_COLLAPSE 27
#define RUST_TCP_RETRANSMIT_ECN_PENDING 28
#define RUST_TCP_RETRANSMIT_ECN_FALLBACK 29
#define RUST_TCP_RETRANSMIT_ECN_SYN_CLEAR 30
#define RUST_TCP_RETRANSMIT_PACKET_COUNT 31
#define RUST_TCP_RETRANSMIT_STATS 32
#define RUST_TCP_RETRANSMIT_NEED_COPY 33
#define RUST_TCP_RETRANSMIT_COPY_TRANSMIT 34
#define RUST_TCP_RETRANSMIT_COPY_SENT 35
#define RUST_TCP_RETRANSMIT_DIRECT_TRANSMIT 36
#define RUST_TCP_RETRANSMIT_BPF_CHECK 37
#define RUST_TCP_RETRANSMIT_BPF_CALL 38
#define RUST_TCP_RETRANSMIT_FAIL_STATS 39
#define RUST_TCP_RETRANSMIT_EVER_RETRANS 40
#define RUST_TCP_RETRANSMIT_TRACE 41

/* Public single-skb wrapper transition points. */
#define RUST_TCP_RETRANSMIT_WRAPPER_ENTRY 42
#define RUST_TCP_RETRANSMIT_WRAPPER_RESULT 43
#define RUST_TCP_RETRANSMIT_MARK_RETRANS 44
#define RUST_TCP_RETRANSMIT_RETRANS_OUT 45
#define RUST_TCP_RETRANSMIT_RETRANS_STAMP 46
#define RUST_TCP_RETRANSMIT_UNDO_RETRANS 47

/* Retransmit-queue transition points. */
#define RUST_TCP_RETRANSMIT_QUEUE_ENTRY 48
#define RUST_TCP_RETRANSMIT_QUEUE_EMPTY 49
#define RUST_TCP_RETRANSMIT_QUEUE_HEAD 50
#define RUST_TCP_RETRANSMIT_QUEUE_HINT 51
#define RUST_TCP_RETRANSMIT_QUEUE_MAX_SEGS 52
#define RUST_TCP_RETRANSMIT_QUEUE_WALK 53
#define RUST_TCP_RETRANSMIT_QUEUE_PACING 54
#define RUST_TCP_RETRANSMIT_QUEUE_CWND 55
#define RUST_TCP_RETRANSMIT_QUEUE_LIMIT_SEGS 56
#define RUST_TCP_RETRANSMIT_QUEUE_LOST_LIMIT 57
#define RUST_TCP_RETRANSMIT_QUEUE_NOT_LOST 58
#define RUST_TCP_RETRANSMIT_QUEUE_HOLE 59
#define RUST_TCP_RETRANSMIT_QUEUE_CA_STATE 60
#define RUST_TCP_RETRANSMIT_QUEUE_SACKED 61
#define RUST_TCP_RETRANSMIT_QUEUE_SACKED_SKIP 62
#define RUST_TCP_RETRANSMIT_QUEUE_SMALL 63
#define RUST_TCP_RETRANSMIT_QUEUE_RETRANSMIT 64
#define RUST_TCP_RETRANSMIT_QUEUE_STAT 65
#define RUST_TCP_RETRANSMIT_QUEUE_REDUCTION 66
#define RUST_TCP_RETRANSMIT_QUEUE_PRR 67
#define RUST_TCP_RETRANSMIT_QUEUE_HEAD_REARM 68
#define RUST_TCP_RETRANSMIT_QUEUE_TIMER 69
#define RUST_TCP_RETRANSMIT_QUEUE_NEXT 70

/* Single-skb state and validation primitives. */
bool rust_helper_tcp_retransmit_probe_pending(struct sock *sk);
void rust_helper_tcp_retransmit_clear_probe(struct sock *sk);
bool rust_helper_tcp_retransmit_in_host_queue(struct sock *sk,
					      struct sk_buff *skb);
u32 rust_helper_tcp_retransmit_skb_seq(const struct sk_buff *skb);
u32 rust_helper_tcp_retransmit_skb_end_seq(const struct sk_buff *skb);
u32 rust_helper_tcp_retransmit_snd_una(const struct sock *sk);
bool rust_helper_tcp_retransmit_has_syn(const struct sk_buff *skb);
void rust_helper_tcp_retransmit_strip_syn(struct sk_buff *skb);
void rust_helper_tcp_retransmit_warn_bad_ack(void);
int rust_helper_tcp_retransmit_trim_head(struct sock *sk,
					 struct sk_buff *skb, u32 delta);
int rust_helper_tcp_retransmit_rebuild_header(struct sock *sk);
unsigned int rust_helper_tcp_retransmit_current_mss(struct sock *sk);
u32 rust_helper_tcp_retransmit_window_end(struct sock *sk);
bool rust_helper_tcp_retransmit_urgent_mode(struct sock *sk);
unsigned int rust_helper_tcp_retransmit_skb_len(const struct sk_buff *skb);

/* Fragmentation, cloning, collapse, and ECN primitives. */
int rust_helper_tcp_retransmit_fragment(struct sock *sk, struct sk_buff *skb,
					unsigned int len,
					unsigned int mss_now);
int rust_helper_tcp_retransmit_unclone(struct sk_buff *skb);
unsigned int rust_helper_tcp_retransmit_resegment(struct sock *sk,
						  struct sk_buff *skb,
						  unsigned int mss_now);
void rust_helper_tcp_retransmit_try_collapse(struct sock *sk,
					     struct sk_buff *skb,
					     unsigned int space);
bool rust_helper_tcp_retransmit_ecn_pending(struct sock *sk);
bool rust_helper_tcp_retransmit_ecn_should_clear(struct sock *sk);
bool rust_helper_tcp_retransmit_syn_ecn(const struct sk_buff *skb);
void rust_helper_tcp_retransmit_clear_syn_ecn(struct sock *sk,
					      struct sk_buff *skb);

/* Accounting, transmit, and completion primitives. */
void rust_helper_tcp_retransmit_account(struct sock *sk,
					struct sk_buff *skb,
					unsigned int segs);
bool rust_helper_tcp_retransmit_needs_copy(const struct sk_buff *skb);
int rust_helper_tcp_retransmit_copy_transmit(struct sock *sk,
					     struct sk_buff *skb);
int rust_helper_tcp_retransmit_transmit(struct sock *sk,
					struct sk_buff *skb);
bool rust_helper_tcp_retransmit_bpf_enabled(const struct sock *sk);
void rust_helper_tcp_retransmit_bpf(struct sock *sk, struct sk_buff *skb,
				    unsigned int segs, int err);
void rust_helper_tcp_retransmit_fail_account(struct sock *sk,
					     unsigned int segs);
void rust_helper_tcp_retransmit_ever(struct sk_buff *skb);
void rust_helper_tcp_retransmit_trace(struct sock *sk, struct sk_buff *skb,
				      int err);
unsigned int rust_helper_tcp_retransmit_pcount(const struct sk_buff *skb);

/* Public wrapper state primitives. */
void rust_helper_tcp_retransmit_debug_leak(const struct sk_buff *skb);
void rust_helper_tcp_retransmit_mark_retrans(struct sk_buff *skb);
void rust_helper_tcp_retransmit_add_out(struct sock *sk, unsigned int segs);
u32 rust_helper_tcp_retransmit_stamp(const struct sock *sk,
				     const struct sk_buff *skb);
u32 rust_helper_tcp_retransmit_retrans_stamp(const struct sock *sk);
void rust_helper_tcp_retransmit_set_retrans_stamp(struct sock *sk, u32 stamp);
int rust_helper_tcp_retransmit_undo(const struct sock *sk);
void rust_helper_tcp_retransmit_set_undo(struct sock *sk, int undo);
void rust_helper_tcp_retransmit_add_undo(struct sock *sk, unsigned int segs);

/* Retransmit-queue selection primitives. */
u32 rust_helper_tcp_retransmit_queue_packets_out(const struct sock *sk);
struct sk_buff *rust_helper_tcp_retransmit_queue_head(const struct sock *sk);
struct sk_buff *rust_helper_tcp_retransmit_queue_initial(const struct sock *sk);
struct sk_buff *rust_helper_tcp_retransmit_queue_next(const struct sk_buff *skb);
u32 rust_helper_tcp_retransmit_queue_max_segs(struct sock *sk);
bool rust_helper_tcp_retransmit_queue_pacing(struct sock *sk);
void rust_helper_tcp_retransmit_queue_set_hint(struct sock *sk,
					       struct sk_buff *skb);
int rust_helper_tcp_retransmit_queue_cwnd_quota(struct sock *sk);
bool rust_helper_tcp_retransmit_queue_lost_limit(const struct sock *sk);
bool rust_helper_tcp_retransmit_queue_is_lost(const struct sk_buff *skb);
bool rust_helper_tcp_retransmit_queue_sacked_retrans(const struct sk_buff *skb);
bool rust_helper_tcp_retransmit_queue_sacked_acked(const struct sk_buff *skb);
bool rust_helper_tcp_retransmit_queue_ca_loss(const struct sock *sk);
bool rust_helper_tcp_retransmit_queue_small(struct sock *sk,
					    struct sk_buff *skb);
void rust_helper_tcp_retransmit_queue_add_stat(struct sock *sk,
					       struct sk_buff *skb,
					       bool loss);
bool rust_helper_tcp_retransmit_queue_in_reduction(struct sock *sk);
void rust_helper_tcp_retransmit_queue_add_prr(struct sock *sk,
					      unsigned int segs);
bool rust_helper_tcp_retransmit_queue_head_match(const struct sock *sk,
						 const struct sk_buff *head,
						 const struct sk_buff *skb);
bool rust_helper_tcp_retransmit_queue_reo_pending(const struct sock *sk);
void rust_helper_tcp_retransmit_queue_rearm(struct sock *sk);

#ifdef CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST
void rust_tcp_retransmit_test_reset(void);
void rust_tcp_retransmit_test_fail_next(unsigned int stage);
void rust_tcp_retransmit_test_set_copy(bool copy);
void rust_tcp_retransmit_test_set_host_busy(bool busy);
void rust_tcp_retransmit_test_set_transport(int result);
int rust_tcp_retransmit_test_count(unsigned int stage);
int rust_tcp_retransmit_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_TCP_RETRANSMIT_PATH */

#endif /* _LINUX_TCP_RETRANSMIT_PATH_RUST_H */
