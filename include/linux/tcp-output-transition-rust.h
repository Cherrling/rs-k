/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Internal helpers and transition points for native Rust TCP output.
 */

#ifndef _LINUX_TCP_OUTPUT_TRANSITION_RUST_H
#define _LINUX_TCP_OUTPUT_TRANSITION_RUST_H

#include <linux/gfp_types.h>
#include <linux/skbuff.h>
#include <linux/types.h>
#include <net/tcp.h>

#ifdef CONFIG_RUST_TCP_OUTPUT_TRANSITION

bool tcp_write_xmit(struct sock *sk, unsigned int mss_now, int nonagle,
		    int push_one, gfp_t gfp);
void tcp_queue_skb(struct sock *sk, struct sk_buff *skb);

#define RUST_TCP_OUTPUT_STAGE_COUNT 64

/* MSS and size-goal transition points. */
#define RUST_TCP_OUTPUT_SEND_MSS_ENTRY 0
#define RUST_TCP_OUTPUT_SEND_MSS_CURRENT 1
#define RUST_TCP_OUTPUT_SEND_MSS_SIZE_GOAL 2

/* Write-queue transition points. */
#define RUST_TCP_OUTPUT_QUEUE_ENTRY 3
#define RUST_TCP_OUTPUT_QUEUE_END_SEQ 4
#define RUST_TCP_OUTPUT_QUEUE_WRITE_SEQ 5
#define RUST_TCP_OUTPUT_QUEUE_HEADER_RELEASE 6
#define RUST_TCP_OUTPUT_QUEUE_DECRYPTED 7
#define RUST_TCP_OUTPUT_QUEUE_ENQUEUE 8
#define RUST_TCP_OUTPUT_QUEUE_WMEM_QUEUED 9
#define RUST_TCP_OUTPUT_QUEUE_WMEM_CHARGE 10

/* Empty-tail removal transition points. */
#define RUST_TCP_OUTPUT_REMOVE_ENTRY 11
#define RUST_TCP_OUTPUT_REMOVE_TAIL 12
#define RUST_TCP_OUTPUT_REMOVE_EMPTY 13
#define RUST_TCP_OUTPUT_REMOVE_UNLINK 14
#define RUST_TCP_OUTPUT_REMOVE_CHRONO 15
#define RUST_TCP_OUTPUT_REMOVE_FREE 16

/* Push transition points. */
#define RUST_TCP_OUTPUT_PUSH_ENTRY 17
#define RUST_TCP_OUTPUT_PUSH_TAIL 18
#define RUST_TCP_OUTPUT_PUSH_FORCED 19
#define RUST_TCP_OUTPUT_PUSH_MARK 20
#define RUST_TCP_OUTPUT_PUSH_URGENT 21
#define RUST_TCP_OUTPUT_PUSH_AUTOCORK 22
#define RUST_TCP_OUTPUT_PUSH_THROTTLE 23
#define RUST_TCP_OUTPUT_PUSH_WAIT 24
#define RUST_TCP_OUTPUT_PUSH_CORK 25
#define RUST_TCP_OUTPUT_PUSH_DISPATCH 26

/* Pending-frame transition points. */
#define RUST_TCP_OUTPUT_PENDING_ENTRY 27
#define RUST_TCP_OUTPUT_PENDING_CLOSED 28
#define RUST_TCP_OUTPUT_PENDING_WRITE 29
#define RUST_TCP_OUTPUT_PENDING_PROBE 30

/* Single-head transition points. */
#define RUST_TCP_OUTPUT_PUSH_ONE_ENTRY 31
#define RUST_TCP_OUTPUT_PUSH_ONE_HEAD 32
#define RUST_TCP_OUTPUT_PUSH_ONE_INVARIANT 33
#define RUST_TCP_OUTPUT_PUSH_ONE_WRITE 34

/* Main transmit-loop transition points. */
#define RUST_TCP_OUTPUT_XMIT_ENTRY 35
#define RUST_TCP_OUTPUT_XMIT_REFRESH 36
#define RUST_TCP_OUTPUT_XMIT_ACCECN 37
#define RUST_TCP_OUTPUT_XMIT_MTU_PROBE 38
#define RUST_TCP_OUTPUT_XMIT_MAX_SEGS 39
#define RUST_TCP_OUTPUT_XMIT_HEAD 40
#define RUST_TCP_OUTPUT_XMIT_REPAIR 41
#define RUST_TCP_OUTPUT_XMIT_PACING 42
#define RUST_TCP_OUTPUT_XMIT_CWND 43
#define RUST_TCP_OUTPUT_XMIT_GROW 44
#define RUST_TCP_OUTPUT_XMIT_TSO_SEGS 45
#define RUST_TCP_OUTPUT_XMIT_SEND_WINDOW 46
#define RUST_TCP_OUTPUT_XMIT_NAGLE 47
#define RUST_TCP_OUTPUT_XMIT_DEFER 48
#define RUST_TCP_OUTPUT_XMIT_SPLIT 49
#define RUST_TCP_OUTPUT_XMIT_FRAGMENT 50
#define RUST_TCP_OUTPUT_XMIT_SMALL_QUEUE 51
#define RUST_TCP_OUTPUT_XMIT_EMPTY 52
#define RUST_TCP_OUTPUT_XMIT_TRANSMIT 53
#define RUST_TCP_OUTPUT_XMIT_NEW_DATA 54
#define RUST_TCP_OUTPUT_XMIT_MINSHALL 55
#define RUST_TCP_OUTPUT_XMIT_SENT 56
#define RUST_TCP_OUTPUT_XMIT_PUSH_ONE 57
#define RUST_TCP_OUTPUT_XMIT_RWND 58
#define RUST_TCP_OUTPUT_XMIT_CWND_VALIDATE 59
#define RUST_TCP_OUTPUT_XMIT_REDUCTION 60
#define RUST_TCP_OUTPUT_XMIT_LOSS_PROBE 61
#define RUST_TCP_OUTPUT_XMIT_RETURN_SENT 62
#define RUST_TCP_OUTPUT_XMIT_RETURN_STALLED 63

/*
 * MSS and queue primitives.
 */
unsigned int rust_helper_tcp_output_current_mss(struct sock *sk);
unsigned int rust_helper_tcp_output_size_goal(struct sock *sk,
					      unsigned int mss_now,
					      bool large_allowed);
struct sk_buff *rust_helper_tcp_output_write_tail(const struct sock *sk);
struct sk_buff *rust_helper_tcp_output_send_head(const struct sock *sk);
u32 rust_helper_tcp_output_skb_end_seq(const struct sk_buff *skb);
u32 rust_helper_tcp_output_write_seq(const struct sock *sk);
void rust_helper_tcp_output_set_write_seq(struct sock *sk, u32 seq);
void rust_helper_tcp_output_header_release(struct sk_buff *skb);
void rust_helper_tcp_output_psp_decrypted(struct sock *sk,
					  struct sk_buff *skb);
void rust_helper_tcp_output_enqueue(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_output_wmem_charge(struct sock *sk, unsigned int size);
bool rust_helper_tcp_output_skb_seq_equal(const struct sk_buff *skb);
void rust_helper_tcp_output_remove_empty(struct sock *sk,
					 struct sk_buff *skb);

/*
 * Push and queue-state primitives.
 */
bool rust_helper_tcp_output_forced_push(const struct sock *sk);
void rust_helper_tcp_output_mark_push(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_output_mark_urgent(struct sock *sk, int flags);
bool rust_helper_tcp_output_should_autocork(struct sock *sk,
					    struct sk_buff *skb,
					    int size_goal);
bool rust_helper_tcp_output_throttle_autocork(struct sock *sk);
void rust_helper_tcp_output_autocork_barrier(void);
bool rust_helper_tcp_output_autocork_completed(struct sock *sk,
					       const struct sk_buff *skb);
gfp_t rust_helper_tcp_output_pending_gfp(struct sock *sk);
gfp_t rust_helper_tcp_output_socket_gfp(const struct sock *sk);
void rust_helper_tcp_output_check_probe(struct sock *sk);
bool rust_helper_tcp_output_skb_is_last(const struct sock *sk,
					const struct sk_buff *skb);
int rust_helper_tcp_output_sk_state(const struct sock *sk);
unsigned int rust_helper_tcp_output_skb_truesize(const struct sk_buff *skb);

/*
 * Main output-loop primitives.
 */
void rust_helper_tcp_output_refresh_mstamp(struct sock *sk);
bool rust_helper_tcp_output_accecn_beacon(struct sock *sk);
int rust_helper_tcp_output_mtu_probe(struct sock *sk);
u32 rust_helper_tcp_output_tso_segs(struct sock *sk, unsigned int mss_now);
bool rust_helper_tcp_output_repair_send(struct sock *sk, struct sk_buff *skb,
					unsigned int mss_now);
bool rust_helper_tcp_output_pacing_check(struct sock *sk);
u32 rust_helper_tcp_output_cwnd_test(struct sock *sk);
void rust_helper_tcp_output_grow_skb(struct sock *sk, struct sk_buff *skb,
				     unsigned int amount);
unsigned int rust_helper_tcp_output_set_tso_segs(struct sk_buff *skb,
						 unsigned int mss_now);
bool rust_helper_tcp_output_send_window_test(struct sock *sk,
					     struct sk_buff *skb,
					     unsigned int mss_now);
bool rust_helper_tcp_output_nagle_test(struct sock *sk, struct sk_buff *skb,
				       unsigned int mss_now, int nonagle);
bool rust_helper_tcp_output_should_defer(struct sock *sk, struct sk_buff *skb,
					 bool *is_cwnd_limited,
					 bool *is_rwnd_limited, u32 max_segs);
bool rust_helper_tcp_output_urgent_mode(struct sock *sk);
unsigned int rust_helper_tcp_output_mss_split_point(struct sock *sk,
						    struct sk_buff *skb,
						    unsigned int mss_now,
						    u32 cwnd_quota,
						    int nonagle);
int rust_helper_tcp_output_fragment(struct sock *sk, struct sk_buff *skb,
				    unsigned int limit, unsigned int mss_now,
				    gfp_t gfp);
bool rust_helper_tcp_output_small_queue_check(struct sock *sk,
					      struct sk_buff *skb);
bool rust_helper_tcp_output_skb_empty(struct sk_buff *skb);
int rust_helper_tcp_output_transmit(struct sock *sk, struct sk_buff *skb,
				    int clone_it, gfp_t gfp);
void rust_helper_tcp_output_new_data_sent(struct sock *sk,
					  struct sk_buff *skb);
void rust_helper_tcp_output_minshall_update(struct sock *sk,
					    unsigned int mss_now,
					    struct sk_buff *skb);
int rust_helper_tcp_output_pcount(const struct sk_buff *skb);
void rust_helper_tcp_output_chrono_start(struct sock *sk, int type);
void rust_helper_tcp_output_chrono_stop(struct sock *sk, int type);
u32 rust_helper_tcp_output_in_flight(struct sock *sk);
u32 rust_helper_tcp_output_snd_cwnd(struct sock *sk);
void rust_helper_tcp_output_cwnd_validate(struct sock *sk,
					  bool is_cwnd_limited);
bool rust_helper_tcp_output_in_reduction(struct sock *sk);
void rust_helper_tcp_output_reduction_out(struct sock *sk,
					  unsigned int sent_pkts);
void rust_helper_tcp_output_schedule_loss_probe(struct sock *sk);
u32 rust_helper_tcp_output_packets_out(struct sock *sk);
bool rust_helper_tcp_output_write_queue_empty(struct sock *sk);
unsigned int rust_helper_tcp_output_missing_bytes(struct sock *sk,
						  struct sk_buff *skb,
						  unsigned int quota,
						  unsigned int mss_now);
unsigned int rust_helper_tcp_output_skb_len(const struct sk_buff *skb);
int rust_helper_tcp_output_skb_pcount(const struct sk_buff *skb);
int rust_helper_tcp_output_tcb_flags(const struct sk_buff *skb);
bool rust_helper_tcp_output_tcb_eor(const struct sk_buff *skb);

#ifdef CONFIG_TCP_OUTPUT_TRANSITION_KUNIT_TEST
void rust_tcp_output_test_reset(void);
void rust_tcp_output_test_fail_next(unsigned int stage);
int rust_tcp_output_test_count(unsigned int stage);
int rust_tcp_output_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_TCP_OUTPUT_TRANSITION */

#endif /* _LINUX_TCP_OUTPUT_TRANSITION_RUST_H */
