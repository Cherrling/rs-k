/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Helpers for native Rust TCP write-queue state.
 */

#ifndef _LINUX_TCP_WRITE_QUEUE_STATE_RUST_H
#define _LINUX_TCP_WRITE_QUEUE_STATE_RUST_H

#include <linux/skbuff.h>
#include <linux/types.h>
#include <net/sock.h>
#include <net/tcp.h>

#define RUST_TCP_WRITE_QUEUE_STAGE_COUNT 34

#define RUST_TCP_WRITE_QUEUE_STAGE_PRESSURE_READ 0
#define RUST_TCP_WRITE_QUEUE_STAGE_PRESSURE_NOW 1
#define RUST_TCP_WRITE_QUEUE_STAGE_PRESSURE_TRY 2
#define RUST_TCP_WRITE_QUEUE_STAGE_LEAVE_READ 3
#define RUST_TCP_WRITE_QUEUE_STAGE_LEAVE_EXCHANGE 4
#define RUST_TCP_WRITE_QUEUE_STAGE_LEAVE_ACCOUNT 5
#define RUST_TCP_WRITE_QUEUE_STAGE_STREAM_SEQ 6
#define RUST_TCP_WRITE_QUEUE_STAGE_STREAM_WAKE 7
#define RUST_TCP_WRITE_QUEUE_STAGE_STREAM_LOWAT 8
#define RUST_TCP_WRITE_QUEUE_STAGE_WMEM_TRY 9
#define RUST_TCP_WRITE_QUEUE_STAGE_WMEM_MIN 10
#define RUST_TCP_WRITE_QUEUE_STAGE_WMEM_QUEUED 11
#define RUST_TCP_WRITE_QUEUE_STAGE_WMEM_FORCE 12
#define RUST_TCP_WRITE_QUEUE_STAGE_WMEM_FORWARD 13
#define RUST_TCP_WRITE_QUEUE_STAGE_PUSH_FLAGS 14
#define RUST_TCP_WRITE_QUEUE_STAGE_PUSH_SEQ 15
#define RUST_TCP_WRITE_QUEUE_STAGE_ENTAIL_ENTRY 16
#define RUST_TCP_WRITE_QUEUE_STAGE_ENTAIL_SEQ 17
#define RUST_TCP_WRITE_QUEUE_STAGE_ENTAIL_INIT 18
#define RUST_TCP_WRITE_QUEUE_STAGE_ENTAIL_RELEASE 19
#define RUST_TCP_WRITE_QUEUE_STAGE_ENTAIL_DECRYPTED 20
#define RUST_TCP_WRITE_QUEUE_STAGE_ENTAIL_ENQUEUE 21
#define RUST_TCP_WRITE_QUEUE_STAGE_ENTAIL_CHARGE 22
#define RUST_TCP_WRITE_QUEUE_STAGE_ENTAIL_NAGLE 23
#define RUST_TCP_WRITE_QUEUE_STAGE_ENTAIL_IDLE 24
#define RUST_TCP_WRITE_QUEUE_STAGE_PURGE_ENTRY 25
#define RUST_TCP_WRITE_QUEUE_STAGE_PURGE_CHRONO 26
#define RUST_TCP_WRITE_QUEUE_STAGE_PURGE_DEQUEUE 27
#define RUST_TCP_WRITE_QUEUE_STAGE_PURGE_ANCHOR 28
#define RUST_TCP_WRITE_QUEUE_STAGE_PURGE_FREE 29
#define RUST_TCP_WRITE_QUEUE_STAGE_PURGE_RTX 30
#define RUST_TCP_WRITE_QUEUE_STAGE_PURGE_TSORTED 31
#define RUST_TCP_WRITE_QUEUE_STAGE_PURGE_HINTS 32
#define RUST_TCP_WRITE_QUEUE_STAGE_PURGE_COUNTERS 33

#ifdef CONFIG_RUST_TCP_WRITE_QUEUE_STATE

unsigned long rust_helper_tcp_write_queue_pressure(void);
unsigned long rust_helper_tcp_write_queue_pressure_now(void);
bool rust_helper_tcp_write_queue_try_pressure(struct sock *sk,
					      unsigned long value);
unsigned long rust_helper_tcp_write_queue_clear_pressure(void);
void rust_helper_tcp_write_queue_account_pressure(struct sock *sk,
						  unsigned long start);

u32 rust_helper_tcp_write_queue_write_seq(const struct sock *sk);
u32 rust_helper_tcp_write_queue_snd_nxt(const struct sock *sk);
u32 rust_helper_tcp_write_queue_notsent_lowat(const struct sock *sk);

bool rust_helper_tcp_write_queue_wmem_schedule(struct sock *sk, int copy);
int rust_helper_tcp_write_queue_wmem_min(const struct sock *sk);
int rust_helper_tcp_write_queue_wmem_queued(const struct sock *sk);
void rust_helper_tcp_write_queue_force_schedule(struct sock *sk, int copy);
int rust_helper_tcp_write_queue_forward_alloc(const struct sock *sk);

void rust_helper_tcp_write_queue_mark_push(struct sk_buff *skb);
void rust_helper_tcp_write_queue_set_pushed_seq(struct tcp_sock *tp);
void rust_helper_tcp_write_queue_init_skb(struct sk_buff *skb, u32 seq);
void rust_helper_tcp_write_queue_clear_nagle_push(struct sock *sk);
void rust_helper_tcp_write_queue_slow_start(struct sock *sk);

void rust_helper_tcp_write_queue_stop_chrono(struct sock *sk);
struct sk_buff *rust_helper_tcp_write_queue_dequeue(struct sock *sk);
void rust_helper_tcp_write_queue_anchor_cleanup(struct sk_buff *skb);
void rust_helper_tcp_write_queue_free_skb(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_write_queue_purge_rtx(struct sock *sk);
void rust_helper_tcp_write_queue_reset_tsorted(struct sock *sk);
void rust_helper_tcp_write_queue_clear_hints(struct sock *sk);
void rust_helper_tcp_write_queue_reset_counters(struct sock *sk);

#ifdef CONFIG_TCP_WRITE_QUEUE_STATE_KUNIT_TEST
void rust_tcp_write_queue_test_reset(void);
void rust_tcp_write_queue_test_fail_next(unsigned int stage);
int rust_tcp_write_queue_test_count(unsigned int stage);
int rust_tcp_write_queue_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_TCP_WRITE_QUEUE_STATE */

#endif /* _LINUX_TCP_WRITE_QUEUE_STATE_RUST_H */
