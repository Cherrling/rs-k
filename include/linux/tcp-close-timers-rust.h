/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Internal helpers and transition points for native Rust TCP close and
 * timer policy.
 */

#ifndef _LINUX_TCP_CLOSE_TIMERS_RUST_H
#define _LINUX_TCP_CLOSE_TIMERS_RUST_H

#include <linux/skbuff.h>
#include <linux/types.h>
#include <net/tcp.h>

#ifdef CONFIG_RUST_TCP_CLOSE_TIMERS

int tcp_close_state(struct sock *sk);
void tcp_send_fin(struct sock *sk);
void __tcp_close(struct sock *sk, long timeout);
int tcp_orphan_retries(struct sock *sk, bool alive);
int tcp_write_timeout(struct sock *sk);
void tcp_probe_timer(struct sock *sk);
void tcp_keepalive_state(struct sock *sk);

#define RUST_TCP_CLOSE_TIMERS_STAGE_COUNT 97

/* Close-state and FIN transition points. */
#define RUST_TCP_CLOSE_STATE_ENTRY			0
#define RUST_TCP_CLOSE_STATE_LOOKUP			1
#define RUST_TCP_CLOSE_STATE_PUBLISH			2
#define RUST_TCP_SEND_FIN_ENTRY				3
#define RUST_TCP_SEND_FIN_TAIL				4
#define RUST_TCP_SEND_FIN_PRESSURE			5
#define RUST_TCP_SEND_FIN_RTX_TAIL			6
#define RUST_TCP_SEND_FIN_APPEND				7
#define RUST_TCP_SEND_FIN_APPEND_SEQ			8
#define RUST_TCP_SEND_FIN_APPEND_WRITE_SEQ		9
#define RUST_TCP_SEND_FIN_RTX_ADVANCE			10
#define RUST_TCP_SEND_FIN_ALLOCATE			11
#define RUST_TCP_SEND_FIN_QUEUE				12
#define RUST_TCP_SEND_FIN_PUSH				13

/* Close orchestration and finalization transition points. */
#define RUST_TCP_CLOSE_ENTRY				14
#define RUST_TCP_CLOSE_SHUTDOWN				15
#define RUST_TCP_CLOSE_LISTEN				16
#define RUST_TCP_CLOSE_LISTEN_STOP			17
#define RUST_TCP_CLOSE_DRAIN				18
#define RUST_TCP_CLOSE_DRAIN_LOOP			19
#define RUST_TCP_CLOSE_CLOSED				20
#define RUST_TCP_CLOSE_REPAIR				21
#define RUST_TCP_CLOSE_UNREAD				22
#define RUST_TCP_CLOSE_LINGER				23
#define RUST_TCP_CLOSE_FIN_STATE			24
#define RUST_TCP_CLOSE_FIN				25
#define RUST_TCP_CLOSE_WAIT				26
#define RUST_TCP_CLOSE_ADJUDGE				27
#define RUST_TCP_CLOSE_HOLD				28
#define RUST_TCP_CLOSE_ORPHAN				29
#define RUST_TCP_CLOSE_BH_LOCK				30
#define RUST_TCP_CLOSE_BACKLOG				31
#define RUST_TCP_CLOSE_ORPHAN_COUNT			32
#define RUST_TCP_CLOSE_RACE_CLOSE			33
#define RUST_TCP_CLOSE_FIN_WAIT2				34
#define RUST_TCP_CLOSE_LINGER_NEGATIVE			35
#define RUST_TCP_CLOSE_LINGER_RESET			36
#define RUST_TCP_CLOSE_LINGER_SHORT			37
#define RUST_TCP_CLOSE_LINGER_WAIT			38
#define RUST_TCP_CLOSE_OOM				39
#define RUST_TCP_CLOSE_OOM_ABORT				40
#define RUST_TCP_CLOSE_NET_DOWN				41
#define RUST_TCP_CLOSE_DESTROY				42
#define RUST_TCP_CLOSE_UNLOCK				43

/* Orphan retry and write-timeout transition points. */
#define RUST_TCP_ORPHAN_ENTRY				44
#define RUST_TCP_ORPHAN_SYSCTL				45
#define RUST_TCP_ORPHAN_ICMP				46
#define RUST_TCP_ORPHAN_ALIVE				47
#define RUST_TCP_WRITE_TIMEOUT_ENTRY			48
#define RUST_TCP_WRITE_TIMEOUT_SYN			49
#define RUST_TCP_WRITE_TIMEOUT_NEGATIVE_ADVICE		50
#define RUST_TCP_WRITE_TIMEOUT_SYN_LIMIT		51
#define RUST_TCP_WRITE_TIMEOUT_SYN_LINEAR		52
#define RUST_TCP_WRITE_TIMEOUT_EXPIRED			53
#define RUST_TCP_WRITE_TIMEOUT_FIRST			54
#define RUST_TCP_WRITE_TIMEOUT_MTU_PROBE		55
#define RUST_TCP_WRITE_TIMEOUT_FIRST_ADVICE		56
#define RUST_TCP_WRITE_TIMEOUT_RETRIES2			57
#define RUST_TCP_WRITE_TIMEOUT_DEAD			58
#define RUST_TCP_WRITE_TIMEOUT_ALIVE			59
#define RUST_TCP_WRITE_TIMEOUT_DEAD_EXPIRED		60
#define RUST_TCP_WRITE_TIMEOUT_RESOURCES		61
#define RUST_TCP_WRITE_TIMEOUT_OOM			62
#define RUST_TCP_WRITE_TIMEOUT_USER			63
#define RUST_TCP_WRITE_TIMEOUT_FASTOPEN			64
#define RUST_TCP_WRITE_TIMEOUT_MPTCP			65
#define RUST_TCP_WRITE_TIMEOUT_BPF			66
#define RUST_TCP_WRITE_TIMEOUT_EXPIRE			67
#define RUST_TCP_WRITE_TIMEOUT_REHASH			68

/* Zero-window probe transition points. */
#define RUST_TCP_PROBE_ENTRY				69
#define RUST_TCP_PROBE_PACKET_HEAD			70
#define RUST_TCP_PROBE_PACKETS_OUT			71
#define RUST_TCP_PROBE_USER_STAMP			72
#define RUST_TCP_PROBE_USER_TIMEOUT			73
#define RUST_TCP_PROBE_LIMIT				74
#define RUST_TCP_PROBE_DEAD				75
#define RUST_TCP_PROBE_BACKOFF				76
#define RUST_TCP_PROBE_RESOURCES			77
#define RUST_TCP_PROBE_ABORT				78
#define RUST_TCP_PROBE_SEND				79

/* Keepalive transition points. */
#define RUST_TCP_KEEPALIVE_ENTRY				80
#define RUST_TCP_KEEPALIVE_REFRESH			81
#define RUST_TCP_KEEPALIVE_FIN_WAIT			82
#define RUST_TCP_KEEPALIVE_LINGER			83
#define RUST_TCP_KEEPALIVE_TIME_WAIT			84
#define RUST_TCP_KEEPALIVE_DEATH				85
#define RUST_TCP_KEEPALIVE_OPEN				86
#define RUST_TCP_KEEPALIVE_PACKETS			87
#define RUST_TCP_KEEPALIVE_ELAPSED			88
#define RUST_TCP_KEEPALIVE_USER_LIMIT			89
#define RUST_TCP_KEEPALIVE_PROBE_LIMIT			90
#define RUST_TCP_KEEPALIVE_WAKEUP				91
#define RUST_TCP_KEEPALIVE_PROBE				92
#define RUST_TCP_KEEPALIVE_RESOURCE			93
#define RUST_TCP_KEEPALIVE_REMAINING			94
#define RUST_TCP_KEEPALIVE_REARM				95
#define RUST_TCP_KEEPALIVE_DONE				96

/*
 * Close-state and FIN primitives.
 */
int rust_helper_tcp_close_sk_state(const struct sock *sk);
void rust_helper_tcp_close_set_state(struct sock *sk, int state);
void rust_helper_tcp_close_set_shutdown(struct sock *sk);
void rust_helper_tcp_close_listen_stop(struct sock *sk);
bool rust_helper_tcp_close_drain_receive(struct sock *sk);
bool rust_helper_tcp_close_is_repair(const struct sock *sk);
bool rust_helper_tcp_close_zero_linger(const struct sock *sk);
void rust_helper_tcp_close_disconnect(struct sock *sk);
void rust_helper_tcp_close_abort_unread(struct sock *sk);
void rust_helper_tcp_close_abort_zero_linger(struct sock *sk);
void rust_helper_tcp_close_wait(struct sock *sk, long timeout);
void rust_helper_tcp_close_orphan_prepare(struct sock *sk);
void rust_helper_tcp_close_bh_lock(struct sock *sk);
void rust_helper_tcp_close_bh_unlock(struct sock *sk);
void rust_helper_tcp_close_release_backlog(struct sock *sk);
void rust_helper_tcp_close_orphan_count_inc(void);
int rust_helper_tcp_close_linger2(const struct sock *sk);
int rust_helper_tcp_close_fin_time(const struct sock *sk);
void rust_helper_tcp_close_reset_keepalive(struct sock *sk, unsigned long len);
void rust_helper_tcp_close_time_wait(struct sock *sk, int state, int timeo);
void rust_helper_tcp_close_abort_linger(struct sock *sk);
bool rust_helper_tcp_close_oom(const struct sock *sk);
void rust_helper_tcp_close_abort_memory(struct sock *sk);
bool rust_helper_tcp_close_net_alive(struct sock *sk);
void rust_helper_tcp_close_no_net(struct sock *sk);
void rust_helper_tcp_close_destroy(struct sock *sk);

struct sk_buff *rust_helper_tcp_send_fin_tail(const struct sock *sk);
struct sk_buff *rust_helper_tcp_send_fin_rtx_tail(const struct sock *sk);
bool rust_helper_tcp_send_fin_memory_pressure(struct sock *sk);
void rust_helper_tcp_send_fin_mark(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_send_fin_advance_rtx(struct sock *sk);
struct sk_buff *rust_helper_tcp_send_fin_alloc(struct sock *sk);
void rust_helper_tcp_send_fin_queue(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_send_fin_push(struct sock *sk);

/*
 * Timer-policy primitives.
 */
int rust_helper_tcp_timer_orphan_sysctl(const struct sock *sk);
bool rust_helper_tcp_timer_soft_error(const struct sock *sk);
unsigned int rust_helper_tcp_timer_retransmits(const struct sock *sk);
bool rust_helper_tcp_timer_syn_state(const struct sock *sk);
bool rust_helper_tcp_timer_syn_sent(const struct sock *sk);
int rust_helper_tcp_timer_syn_retries(const struct sock *sk);
int rust_helper_tcp_timer_syn_linear(const struct sock *sk);
int rust_helper_tcp_timer_retries1(const struct sock *sk);
int rust_helper_tcp_timer_retries2(const struct sock *sk);
bool rust_helper_tcp_timer_timed_out(struct sock *sk, unsigned int boundary,
				     unsigned int timeout);
void rust_helper_tcp_timer_negative_advice(struct sock *sk);
void rust_helper_tcp_timer_mtu_probing(struct sock *sk);
bool rust_helper_tcp_timer_dead(const struct sock *sk);
bool rust_helper_tcp_timer_orphan_alive(const struct sock *sk);
bool rust_helper_tcp_timer_out_of_resources(struct sock *sk, bool reset);
unsigned int rust_helper_tcp_timer_user_timeout(const struct sock *sk);
void rust_helper_tcp_timer_fastopen_blackhole(struct sock *sk, bool expired);
void rust_helper_tcp_timer_mptcp_blackhole(struct sock *sk, bool expired);
void rust_helper_tcp_timer_bpf(struct sock *sk, bool expired);
void rust_helper_tcp_timer_write_err(struct sock *sk);
bool rust_helper_tcp_timer_rethink_txhash(struct sock *sk);
void rust_helper_tcp_timer_rehash_stat(struct sock *sk);

struct sk_buff *rust_helper_tcp_probe_head(const struct sock *sk);
unsigned int rust_helper_tcp_probe_packets_out(const struct sock *sk);
unsigned int rust_helper_tcp_probe_count(const struct sock *sk);
unsigned int rust_helper_tcp_probe_stamp(const struct sock *sk);
unsigned int rust_helper_tcp_probe_now(void);
void rust_helper_tcp_probe_set_stamp(struct sock *sk, unsigned int stamp);
void rust_helper_tcp_probe_reset(struct sock *sk);
bool rust_helper_tcp_probe_user_expired(struct sock *sk);
int rust_helper_tcp_probe_limit(const struct sock *sk);
int rust_helper_tcp_probe_backoff(const struct sock *sk);
unsigned int rust_helper_tcp_probe_rto_max(const struct sock *sk);
void rust_helper_tcp_probe_send(struct sock *sk);

void rust_helper_tcp_keepalive_refresh(struct sock *sk);
void rust_helper_tcp_keepalive_listen_warn(void);
bool rust_helper_tcp_keepalive_dead(const struct sock *sk);
int rust_helper_tcp_keepalive_linger2(const struct sock *sk);
int rust_helper_tcp_keepalive_fin_time(const struct sock *sk);
void rust_helper_tcp_keepalive_time_wait(struct sock *sk, int timeo);
void rust_helper_tcp_keepalive_reset(struct sock *sk, unsigned long len);
void rust_helper_tcp_keepalive_reset_short(struct sock *sk);
void rust_helper_tcp_keepalive_reset_state(struct sock *sk);
void rust_helper_tcp_keepalive_reset_timeout(struct sock *sk);
void rust_helper_tcp_keepalive_done(struct sock *sk);
bool rust_helper_tcp_keepalive_open(const struct sock *sk);
bool rust_helper_tcp_keepalive_packets(const struct sock *sk);
unsigned int rust_helper_tcp_keepalive_time_when(const struct sock *sk);
unsigned int rust_helper_tcp_keepalive_elapsed(const struct sock *sk);
unsigned int rust_helper_tcp_keepalive_user_timeout(const struct sock *sk);
bool rust_helper_tcp_keepalive_user_expired(const struct sock *sk,
					    unsigned int elapsed);
int rust_helper_tcp_keepalive_probe_count(const struct sock *sk);
unsigned int rust_helper_tcp_keepalive_probe_count_value(const struct sock *sk);
int rust_helper_tcp_keepalive_wakeup(struct sock *sk);
void rust_helper_tcp_keepalive_probe_inc(struct sock *sk);
unsigned int rust_helper_tcp_keepalive_interval(const struct sock *sk);
unsigned int rust_helper_tcp_keepalive_resource_interval(void);
unsigned int rust_helper_tcp_keepalive_remaining(const struct sock *sk);

#ifdef CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST
void rust_tcp_close_timers_test_reset(void);
void rust_tcp_close_timers_test_fail_next(unsigned int stage);
int rust_tcp_close_timers_test_count(unsigned int stage);
int rust_tcp_close_timers_test_failure_count(void);
int rust_tcp_close_timers_test_transition(int state);
void rust_tcp_close_timers_test_observe_all(void);
void rust_tcp_close_timers_test_set_fin_memory_pressure(bool pressure);
#endif

#endif /* CONFIG_RUST_TCP_CLOSE_TIMERS */

#endif /* _LINUX_TCP_CLOSE_TIMERS_RUST_H */
