/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust TCP connection and request state.
 */

#ifndef _LINUX_TCP_CONNECTION_RUST_H
#define _LINUX_TCP_CONNECTION_RUST_H

#include <linux/net.h>
#include <linux/skbuff.h>
#include <linux/types.h>
#include <net/dst.h>
#include <net/request_sock.h>
#include <net/route.h>
#include <net/sock.h>
#include <net/tcp.h>

#define RUST_TCP_FAIL_CONNECT_ROUTE 1
#define RUST_TCP_FAIL_CONNECT_HASH 2
#define RUST_TCP_FAIL_CONNECT_REDIRECT 3
#define RUST_TCP_FAIL_CONNECT_FASTOPEN 4
#define RUST_TCP_FAIL_REQUEST 5
#define RUST_TCP_FAIL_REQUEST_WINDOW 6
#define RUST_TCP_FAIL_RECEIVE 7
#define RUST_TCP_FAIL_DESTROY 8

#define RUST_TCP_EVENT_CONNECT 0
#define RUST_TCP_EVENT_CONNECT_ROLLBACK 1
#define RUST_TCP_EVENT_REQUEST 2
#define RUST_TCP_EVENT_REQUEST_DROP 3
#define RUST_TCP_EVENT_REQUEST_WINDOW 4
#define RUST_TCP_EVENT_RECEIVE_FAST 5
#define RUST_TCP_EVENT_RECEIVE_CHECKSUM 6
#define RUST_TCP_EVENT_RECEIVE_STATE 7
#define RUST_TCP_EVENT_RECEIVE_RESET 8
#define RUST_TCP_EVENT_INIT 9
#define RUST_TCP_EVENT_DESTROY 10
#define RUST_TCP_EVENT_MAX 11

#define RUST_TCPOLEN_TSTAMP_ALIGNED TCPOLEN_TSTAMP_ALIGNED

#ifdef CONFIG_RUST_TCP_CONNECTION_CORE

int tcp_v4_connect(struct sock *sk, struct sockaddr_unsized *uaddr,
		   int addr_len);
int tcp_v4_conn_request(struct sock *sk, struct sk_buff *skb);
void tcp_openreq_init_rwin(struct request_sock *req,
			   const struct sock *sk_listener,
			   const struct dst_entry *dst);
int tcp_v4_do_rcv(struct sock *sk, struct sk_buff *skb);
int tcp_v4_init_sock(struct sock *sk);
void tcp_v4_destroy_sock(struct sock *sk);

bool rust_helper_tcp_connect_route_error(const struct rtable *rt);
int rust_helper_tcp_connect_route_errno(const struct rtable *rt);
struct rtable *rust_helper_tcp_connect_route(struct sock *sk,
					     struct sockaddr_unsized *uaddr,
					     __be32 *daddr, __be16 *orig_sport,
					     __be16 *orig_dport);
void rust_helper_tcp_connect_route_put(struct rtable *rt);
void rust_helper_tcp_connect_route_error_stats(struct sock *sk, int err);
bool rust_helper_tcp_connect_route_unicast(const struct rtable *rt);
int rust_helper_tcp_connect_prepare(struct sock *sk, __be32 daddr,
				    __be16 dport);
void rust_helper_tcp_set_state(struct sock *sk, int state);
int rust_helper_tcp_connect_hash(struct sock *sk);
void rust_helper_tcp_connect_txhash(struct sock *sk);
int rust_helper_tcp_connect_commit(struct sock *sk, struct rtable **rt,
				   __be16 orig_sport, __be16 orig_dport);
void rust_helper_tcp_connect_secure_seq(struct sock *sk, __be16 dport);
void rust_helper_tcp_connect_random_id(struct sock *sk);
bool rust_helper_tcp_connect_fastopen(struct sock *sk, int *err);
int rust_helper_tcp_connect_finish(struct sock *sk);
void rust_helper_tcp_connect_rollback(struct sock *sk);

bool rust_helper_tcp_conn_request_route_allowed(const struct sk_buff *skb);
int rust_helper_tcp_conn_request_core(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_listendrop(struct sock *sk);

int rust_helper_tcp_rwin_full_space(const struct sock *sk);
u32 rust_helper_tcp_rwin_mss(const struct sock *sk,
			     const struct dst_entry *dst);
u32 rust_helper_tcp_rwin_window_clamp(const struct sock *sk);
u32 rust_helper_tcp_rwin_dst_window(const struct dst_entry *dst);
u32 rust_helper_tcp_rwin_dst_initial(const struct dst_entry *dst);
bool rust_helper_tcp_rwin_user_locked(const struct sock *sk);
u32 rust_helper_tcp_rwin_bpf(struct request_sock *req);
bool rust_helper_tcp_rwin_tstamp_ok(const struct request_sock *req);
bool rust_helper_tcp_rwin_wscale_ok(const struct request_sock *req);
void rust_helper_tcp_rwin_select(const struct sock *sk, int space, u32 mss,
				 u32 *rcv_wnd, u32 *window_clamp,
				 bool wscale_ok, u8 *rcv_wscale, u32 initial);
void rust_helper_tcp_rwin_store(struct request_sock *req, u32 rcv_wnd,
				u32 window_clamp, u8 rcv_wscale);

int rust_helper_tcp_state(const struct sock *sk);
unsigned int rust_helper_tcp_rx_policy(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_rx_established(struct sock *sk, struct sk_buff *skb);
bool rust_helper_tcp_rx_checksum(struct sk_buff *skb);
struct sock *rust_helper_tcp_rx_cookie(struct sock *sk, struct sk_buff *skb);
unsigned int rust_helper_tcp_rx_child(struct sock *sk, struct sock *child,
				      struct sk_buff *skb);
void rust_helper_tcp_sock_put(struct sock *sk);
void rust_helper_tcp_rx_save_rps(struct sock *sk, struct sk_buff *skb);
unsigned int rust_helper_tcp_rx_state(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_rx_reset(struct sock *sk, struct sk_buff *skb,
			      unsigned int reason);
void rust_helper_tcp_rx_drop(struct sock *sk, struct sk_buff *skb,
			     unsigned int reason);
void rust_helper_tcp_rx_input_error(struct sock *sk);
void rust_helper_tcp_rx_checksum_error(struct sock *sk, struct sk_buff *skb);

void rust_helper_tcp_init_sock(struct sock *sk);
void rust_helper_tcp_init_ipv4_ops(struct sock *sk);
void rust_helper_tcp_destroy_release_frags(struct sock *sk);
void rust_helper_tcp_destroy_user_frags(struct sock *sk);
void rust_helper_tcp_destroy_trace(struct sock *sk);
void rust_helper_tcp_destroy_xmit_timers(struct sock *sk);
void rust_helper_tcp_destroy_congestion(struct sock *sk);
void rust_helper_tcp_destroy_ulp(struct sock *sk);
void rust_helper_tcp_destroy_write_queue(struct sock *sk);
void rust_helper_tcp_destroy_fastopen_check(struct sock *sk);
void rust_helper_tcp_destroy_ofo_queue(struct sock *sk);
bool rust_helper_tcp_destroy_has_bind_hash(const struct sock *sk);
void rust_helper_tcp_destroy_put_port(struct sock *sk);
void rust_helper_tcp_destroy_check_fastopen_req(struct sock *sk);
void rust_helper_tcp_destroy_fastopen_req(struct sock *sk);
void rust_helper_tcp_destroy_fastopen_cipher(struct sock *sk);
void rust_helper_tcp_destroy_saved_syn(struct sock *sk);
void rust_helper_tcp_destroy_socket_accounting(struct sock *sk);

#ifdef CONFIG_TCP_CONNECTION_CORE_KUNIT_TEST

bool rust_helper_tcp_test_failure(unsigned int stage);
void rust_tcp_test_fail_next(unsigned int stage);
void rust_tcp_test_reset(void);
unsigned int rust_tcp_test_failure_count(void);
void rust_helper_tcp_test_event(unsigned int event);
unsigned int rust_tcp_test_event_count(unsigned int event);

#endif

#endif /* CONFIG_RUST_TCP_CONNECTION_CORE */

#endif /* _LINUX_TCP_CONNECTION_RUST_H */
