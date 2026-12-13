/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust UDP datagram receive state.
 */

#ifndef _LINUX_UDP_RECEIVE_STATE_RUST_H
#define _LINUX_UDP_RECEIVE_STATE_RUST_H

#include <linux/net.h>
#include <linux/skbuff.h>
#include <linux/types.h>
#include <net/sock.h>
#include <net/udp.h>

struct msghdr;
struct net;

#define RUST_UDP_RECEIVE_STAT_CSUMERRORS UDP_MIB_CSUMERRORS
#define RUST_UDP_RECEIVE_STAT_INERRORS UDP_MIB_INERRORS
#define RUST_UDP_RECEIVE_STAT_RCVBUFERRORS UDP_MIB_RCVBUFERRORS
#define RUST_UDP_RECEIVE_STAT_MEMERRORS UDP_MIB_MEMERRORS
#define RUST_UDP_RECEIVE_STAT_INDATAGRAMS UDP_MIB_INDATAGRAMS
#define RUST_UDP_RECEIVE_STAT_IGNOREDMULTI UDP_MIB_IGNOREDMULTI

#define RUST_UDP_RECEIVE_EVENT_RECVMSG 0
#define RUST_UDP_RECEIVE_EVENT_READ_SKB 1
#define RUST_UDP_RECEIVE_EVENT_CONSUME 2
#define RUST_UDP_RECEIVE_EVENT_PEEK 3
#define RUST_UDP_RECEIVE_EVENT_TRUNC 4
#define RUST_UDP_RECEIVE_EVENT_CSUM_ERROR 5
#define RUST_UDP_RECEIVE_EVENT_RETRY 6
#define RUST_UDP_RECEIVE_EVENT_ENCAP 7
#define RUST_UDP_RECEIVE_EVENT_FILTER 8
#define RUST_UDP_RECEIVE_EVENT_ENQUEUE 9
#define RUST_UDP_RECEIVE_EVENT_MCAST 10
#define RUST_UDP_RECEIVE_EVENT_UNICAST 11
#define RUST_UDP_RECEIVE_EVENT_GSO 12
#define RUST_UDP_RECEIVE_EVENT_DROP 13
#define RUST_UDP_RECEIVE_EVENT_FAILURE 14
#define RUST_UDP_RECEIVE_EVENT_MAX 15

#define RUST_UDP_RECEIVE_FAIL_COPY 1
#define RUST_UDP_RECEIVE_FAIL_ENQUEUE 2

#ifdef CONFIG_RUST_UDP_RECEIVE_STATE

int rust_udp_first_packet_length(struct sock *sk);
int rust_udp_csum_init(struct sk_buff *skb);
int rust_udp_unicast_deliver(struct sock *sk, struct sk_buff *skb);
int rust_udp_multicast_deliver(const struct net *net, struct sk_buff *skb,
			       __be32 saddr, __be32 daddr);

struct sk_buff *rust_helper_udp_receive_dequeue(struct sock *sk,
						unsigned int flags, int *off,
						int *err);
int rust_helper_udp_receive_recv_error(struct sock *sk, struct msghdr *msg,
				       size_t len);
int rust_helper_udp_receive_peek_offset(const struct sock *sk, int flags);
void rust_helper_udp_receive_peek_bwd(struct sock *sk, int len);
unsigned int rust_helper_udp_receive_skb_len(struct sk_buff *skb);
bool rust_helper_udp_receive_csum_unnecessary(struct sk_buff *skb);
bool rust_helper_udp_receive_skb_is_linear(struct sk_buff *skb);
int rust_helper_udp_receive_copy_linear(struct sk_buff *skb, int len, int off,
					struct msghdr *msg);
int rust_helper_udp_receive_copy_datagram(struct sk_buff *skb, int off,
					  struct msghdr *msg, int len);
int rust_helper_udp_receive_copy_csum_datagram(struct sk_buff *skb, int off,
					       struct msghdr *msg, int len);
void rust_helper_udp_receive_cmsgs(struct msghdr *msg, struct sock *sk,
				   struct sk_buff *skb);
void rust_helper_udp_receive_address(struct msghdr *msg, struct sock *sk,
				     struct sk_buff *skb);
bool rust_helper_udp_receive_gro_enabled(const struct sock *sk);
void rust_helper_udp_receive_udp_cmsg(struct msghdr *msg, struct sock *sk,
				      struct sk_buff *skb);
bool rust_helper_udp_receive_inet_cmsg(const struct sock *sk);
void rust_helper_udp_receive_ip_cmsg(struct msghdr *msg, struct sock *sk,
				     struct sk_buff *skb, int off);
bool rust_helper_udp_receive_queue_drop(struct sock *sk, struct sk_buff *skb,
					int flags);
void rust_helper_udp_receive_drop_skb(struct sock *sk, struct sk_buff *skb,
				      unsigned int reason);
void rust_helper_udp_receive_kfree_skb(struct sk_buff *skb,
				       unsigned int reason);
void rust_helper_udp_receive_drops_inc(struct sock *sk);
void rust_helper_udp_receive_owner(struct sock *sk, struct sk_buff *skb);
void rust_helper_udp_receive_cond_resched(void);
void rust_helper_udp_receive_inc_stat(const struct net *net, unsigned int stat);

bool rust_helper_udp_receive_peeking_with_offset(const struct sock *sk);
bool rust_helper_udp_receive_skb_shared(const struct sk_buff *skb);
void rust_helper_udp_receive_skb_orphan(struct sk_buff *skb);
void rust_helper_udp_receive_skb_defer_free(struct sk_buff *skb);
bool rust_helper_udp_receive_skb_unref(struct sk_buff *skb);
bool rust_helper_udp_receive_skb_has_head_state(const struct sk_buff *skb);
void rust_helper_udp_receive_skb_release_head_state(struct sk_buff *skb);
void rust_helper_udp_receive_consume_stateless(struct sk_buff *skb);

struct sk_buff *rust_helper_udp_receive_reader_peek(struct sock *sk);
void rust_helper_udp_receive_reader_lock(struct sock *sk);
void rust_helper_udp_receive_reader_unlock(struct sock *sk);
bool rust_helper_udp_receive_producer_empty(struct sock *sk);
void rust_helper_udp_receive_queue_lock(struct sock *sk);
void rust_helper_udp_receive_queue_unlock(struct sock *sk);
void rust_helper_udp_receive_splice(struct sock *sk);
void rust_helper_udp_receive_unlink(struct sock *sk, struct sk_buff *skb);
bool rust_helper_udp_receive_checksum_complete(struct sk_buff *skb);
void rust_helper_udp_receive_csum_unnecessary_set(struct sk_buff *skb);
int rust_helper_udp_receive_skb_truesize(const struct sk_buff *skb);
void rust_helper_udp_receive_rmem_release(struct sock *sk, unsigned int size,
					  int partial, bool queue_locked);
int rust_helper_udp_receive_queued_output(struct sock *sk);
const struct net *rust_helper_udp_receive_net(const struct sock *sk);
bool rust_helper_udp_receive_is_outq(int cmd);
bool rust_helper_udp_receive_is_inq(int cmd);

bool rust_helper_udp_receive_xfrm(struct sock *sk, struct sk_buff *skb);
void rust_helper_udp_receive_netfilter_reset(struct sk_buff *skb);
bool rust_helper_udp_receive_encap_callable(struct sock *sk);
int rust_helper_udp_receive_encap_call(struct sock *sk, struct sk_buff *skb);
bool rust_helper_udp_receive_filter_present(struct sock *sk);
unsigned int rust_helper_udp_receive_filter(struct sock *sk,
					    struct sk_buff *skb);
void rust_helper_udp_receive_pull_header(struct sk_buff *skb);
void rust_helper_udp_receive_pktinfo(struct sock *sk, struct sk_buff *skb);
void rust_helper_udp_receive_queue_prepare(struct sock *sk,
					   struct sk_buff *skb);
int rust_helper_udp_receive_enqueue(struct sock *sk, struct sk_buff *skb);
void rust_helper_udp_receive_trace_fail(int rc, struct sock *sk,
					struct sk_buff *skb);
bool rust_helper_udp_receive_unexpected_gso(struct sock *sk,
					    struct sk_buff *skb);
void rust_helper_udp_receive_gso_prepare(struct sk_buff *skb);
struct sk_buff *rust_helper_udp_receive_gso_segment(struct sock *sk,
						    struct sk_buff *skb);
struct sk_buff *rust_helper_udp_receive_skb_next(const struct sk_buff *skb);
void rust_helper_udp_receive_segment_detach(struct sk_buff *skb);
void rust_helper_udp_receive_segment_pull(struct sk_buff *skb);
void rust_helper_udp_receive_segment_csum(struct sk_buff *skb);
void rust_helper_udp_receive_protocol_deliver(struct sk_buff *skb, int proto);

int rust_helper_udp_receive_csum_zero_check(struct sk_buff *skb);
bool rust_helper_udp_receive_ip_summed_complete(const struct sk_buff *skb);
bool rust_helper_udp_receive_csum_valid(const struct sk_buff *skb);
bool rust_helper_udp_receive_csum_complete_sw(const struct sk_buff *skb);
void rust_helper_udp_receive_csum_complete_unset(struct sk_buff *skb);
void rust_helper_udp_receive_convert_csum(struct sock *sk, struct sk_buff *skb);

typedef bool (*rust_udp_receive_mcast_visitor)(void *ctx, struct sock *sk);
void rust_helper_udp_receive_mcast_walk(const struct net *net,
					struct sk_buff *skb, __be32 saddr,
					__be32 daddr,
					rust_udp_receive_mcast_visitor visit,
					void *ctx);
struct sk_buff *rust_helper_udp_receive_clone(struct sk_buff *skb);
void rust_helper_udp_receive_consume_skb(struct sk_buff *skb);

#ifdef CONFIG_UDP_RECEIVE_STATE_KUNIT_TEST

bool rust_helper_udp_receive_test_failure(unsigned int stage);
void rust_udp_receive_test_fail_next(unsigned int stage);
void rust_udp_receive_test_reset(void);
unsigned int rust_udp_receive_test_failure_count(void);
void rust_helper_udp_receive_test_event(unsigned int event);
unsigned int rust_udp_receive_test_event_count(unsigned int event);

#endif

#endif /* CONFIG_RUST_UDP_RECEIVE_STATE */

#endif /* _LINUX_UDP_RECEIVE_STATE_RUST_H */
