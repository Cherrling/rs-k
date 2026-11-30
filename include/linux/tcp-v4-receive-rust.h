/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for the native Rust IPv4 TCP receive entry.
 */

#ifndef _LINUX_TCP_V4_RECEIVE_RUST_H
#define _LINUX_TCP_V4_RECEIVE_RUST_H

#include <linux/skbuff.h>
#include <linux/types.h>
#include <net/inet_hashtables.h>
#include <net/net_namespace.h>
#include <net/request_sock.h>
#include <net/sock.h>
#include <net/tcp.h>

#define RUST_TCP_V4_EVENT_PACKET_HOST 0
#define RUST_TCP_V4_EVENT_LOOKUP 1
#define RUST_TCP_V4_EVENT_REQUEST 2
#define RUST_TCP_V4_EVENT_TIME_WAIT 3
#define RUST_TCP_V4_EVENT_PROCESS 4
#define RUST_TCP_V4_EVENT_LISTENER 5
#define RUST_TCP_V4_EVENT_ESTABLISHED 6
#define RUST_TCP_V4_EVENT_BACKLOG 7
#define RUST_TCP_V4_EVENT_NO_SOCKET 8
#define RUST_TCP_V4_EVENT_FILTER 9
#define RUST_TCP_V4_EVENT_CHECKSUM 10
#define RUST_TCP_V4_EVENT_DROP 11
#define RUST_TCP_V4_EVENT_POLICY 12
#define RUST_TCP_V4_EVENT_HASH 13
#define RUST_TCP_V4_EVENT_FILL 14
#define RUST_TCP_V4_EVENT_MAX 15

#define RUST_TCP_V4_FAIL_PROCESS 1

#ifdef CONFIG_RUST_TCP_V4_RECEIVE_ENTRY

struct net *rust_helper_tcp_v4_net(const struct sk_buff *skb);
void rust_helper_tcp_v4_inc_inseg(struct net *net);
bool rust_helper_tcp_v4_packet_host(const struct sk_buff *skb);
bool rust_helper_tcp_v4_pull(struct sk_buff *skb, unsigned int len);
const struct tcphdr *rust_helper_tcp_v4_tcp_header(const struct sk_buff *skb);
int rust_helper_tcp_v4_hdrlen(const struct tcphdr *th);
int rust_helper_tcp_v4_sdif(const struct sk_buff *skb);
int rust_helper_tcp_v4_dif(const struct sk_buff *skb);
bool rust_helper_tcp_v4_checksum_init(struct sk_buff *skb);
bool rust_helper_tcp_v4_checksum_complete(struct sk_buff *skb);

struct sock *rust_helper_tcp_v4_lookup(struct sk_buff *skb, int doff,
				       __be16 sport, __be16 dport, int sdif,
				       bool *refcounted);
int rust_helper_tcp_v4_state(const struct sock *sk);
struct request_sock *rust_helper_tcp_v4_request(const struct sock *sk);
struct sock *
rust_helper_tcp_v4_request_listener(const struct request_sock *req);
void rust_helper_tcp_v4_reqsk_put(struct request_sock *req);
void rust_helper_tcp_v4_reqsk_queue_drop_and_put(struct sock *sk,
						 struct request_sock *req);
struct sock *rust_helper_tcp_v4_reuseport_migrate(struct sock *sk,
						  struct request_sock *req,
						  struct sk_buff *skb);
void rust_helper_tcp_v4_sock_hold(struct sock *sk);
void rust_helper_tcp_v4_sock_put(struct sock *sk);

bool rust_helper_tcp_v4_xfrm_policy(const struct sock *sk, struct sk_buff *skb);
unsigned int rust_helper_tcp_v4_inbound_hash(struct sock *sk,
					     const struct request_sock *req,
					     const struct sk_buff *skb, int dif,
					     int sdif);
unsigned int rust_helper_tcp_v4_filter(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_v4_fill_cb(struct sk_buff *skb);
void rust_helper_tcp_v4_restore_cb(struct sk_buff *skb);
void rust_helper_tcp_v4_set_tw_isn(struct sk_buff *skb, u32 isn);
void rust_helper_tcp_v4_nf_reset(struct sk_buff *skb);
void rust_helper_tcp_v4_clear_dev(struct sk_buff *skb);

struct sock *rust_helper_tcp_v4_check_req(struct sock *sk, struct sk_buff *skb,
					  struct request_sock *req,
					  bool *req_stolen,
					  unsigned int *reason);
unsigned int rust_helper_tcp_v4_child_process(struct sock *sk,
					      struct sock *child,
					      struct sk_buff *skb);
void rust_helper_tcp_v4_send_reset_from_reason(struct sock *sk,
					       struct sk_buff *skb,
					       unsigned int reason);
void rust_helper_tcp_v4_send_timewait_reset(struct sock *sk,
					    struct sk_buff *skb);
void rust_helper_tcp_v4_drop(struct sock *sk, struct sk_buff *skb,
			     unsigned int reason);
void rust_helper_tcp_v4_drops_skbadd(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_v4_input_error(struct net *net);
void rust_helper_tcp_v4_checksum_error(struct net *net, struct sk_buff *skb);

bool rust_helper_tcp_v4_min_ttl_drop(const struct sock *sk,
				     const struct sk_buff *skb);
void rust_helper_tcp_v4_incoming_cpu_update(struct sock *sk);
void rust_helper_tcp_v4_bh_lock_sock(struct sock *sk);
void rust_helper_tcp_v4_bh_unlock_sock(struct sock *sk);
void rust_helper_tcp_v4_segs_in(struct sock *sk, const struct sk_buff *skb);
bool rust_helper_tcp_v4_owned_by_user(const struct sock *sk);
unsigned int rust_helper_tcp_v4_add_backlog(struct sock *sk,
					    struct sk_buff *skb);

int rust_helper_tcp_v4_tw_process(struct sock *sk, struct sk_buff *skb,
				  u32 *isn, unsigned int *reason);
struct sock *rust_helper_tcp_v4_lookup_listener(struct net *net,
						struct sk_buff *skb, int doff,
						int sdif);
void rust_helper_tcp_v4_tw_deschedule_put(struct sock *sk);
void rust_helper_tcp_v4_tw_put(struct sock *sk);
unsigned int rust_helper_tcp_v4_tw_policy(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_v4_timewait_ack(struct sock *sk, struct sk_buff *skb,
				     int tw_status);

#ifdef CONFIG_TCP_V4_RECEIVE_ENTRY_KUNIT_TEST

bool rust_helper_tcp_v4_test_failure(unsigned int stage);
void rust_tcp_v4_test_fail_next(unsigned int stage);
void rust_tcp_v4_test_reset(void);
unsigned int rust_tcp_v4_test_failure_count(void);
void rust_helper_tcp_v4_test_event(unsigned int event);
unsigned int rust_tcp_v4_test_event_count(unsigned int event);
void rust_helper_tcp_v4_test_reason(unsigned int reason);
unsigned int rust_tcp_v4_test_last_reason(void);

#endif /* CONFIG_TCP_V4_RECEIVE_ENTRY_KUNIT_TEST */

#endif /* CONFIG_RUST_TCP_V4_RECEIVE_ENTRY */

#endif /* _LINUX_TCP_V4_RECEIVE_RUST_H */
