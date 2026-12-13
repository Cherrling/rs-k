/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust UDP send and checksum state.
 */

#ifndef _LINUX_UDP_SEND_STATE_RUST_H
#define _LINUX_UDP_SEND_STATE_RUST_H

#include <linux/net.h>
#include <linux/skbuff.h>
#include <linux/types.h>
#include <net/sock.h>
#include <net/udp.h>

struct flowi4;
struct inet_cork;

#define RUST_UDP_SEND_EVENT_SEND 0
#define RUST_UDP_SEND_EVENT_GSO 1
#define RUST_UDP_SEND_EVENT_NO_CHECK 2
#define RUST_UDP_SEND_EVENT_HW_CSUM 3
#define RUST_UDP_SEND_EVENT_SW_CSUM 4
#define RUST_UDP_SEND_EVENT_SEND_ERROR 5
#define RUST_UDP_SEND_EVENT_SNDBUF_ERROR 6
#define RUST_UDP_SEND_EVENT_OUT_DATAGRAM 7
#define RUST_UDP_SEND_EVENT_FLUSH 8
#define RUST_UDP_SEND_EVENT_PUSH 9
#define RUST_UDP_SEND_EVENT_SPLICE 10
#define RUST_UDP_SEND_EVENT_HWCSUM_LINEAR 11
#define RUST_UDP_SEND_EVENT_HWCSUM_FRAGS 12
#define RUST_UDP_SEND_EVENT_SET_CSUM 13
#define RUST_UDP_SEND_EVENT_FAILURE 14
#define RUST_UDP_SEND_EVENT_MAX 15

#define RUST_UDP_SEND_FAIL_EMIT 1

#ifdef CONFIG_RUST_UDP_SEND_STATE

int udp_send_skb(struct sk_buff *skb, struct flowi4 *fl4,
		 struct inet_cork *cork);
int udp_push_pending_frames(struct sock *sk);
void udp_flush_pending_frames(struct sock *sk);
void udp_splice_eof(struct socket *sock);
void udp4_hwcsum(struct sk_buff *skb, __be32 src, __be32 dst);
void udp_set_csum(bool nocheck, struct sk_buff *skb, __be32 saddr, __be32 daddr,
		  int len);

struct sock *rust_helper_udp_send_skb_owner(const struct sk_buff *skb);
unsigned short rust_helper_udp_send_sport(const struct sock *sk);
unsigned short rust_helper_udp_send_dport(const struct flowi4 *fl4);
void rust_helper_udp_send_offsets(const struct sk_buff *skb, int *len,
				  int *datalen);
unsigned int rust_helper_udp_send_network_header_len(const struct sk_buff *skb);
void rust_helper_udp_send_set_header(struct sk_buff *skb, unsigned short source,
				     unsigned short dest, int len);
int rust_helper_udp_send_cork_gso_size(const struct inet_cork *cork);
int rust_helper_udp_send_cork_fragsize(const struct inet_cork *cork);
bool rust_helper_udp_send_no_check(const struct sock *sk);
bool rust_helper_udp_send_dst_xfrm(const struct sk_buff *skb);
void rust_helper_udp_send_set_gso(struct sk_buff *skb, int gso_size,
				  unsigned int gso_segs);
bool rust_helper_udp_send_partial(const struct sk_buff *skb);
void rust_helper_udp_send_set_none(struct sk_buff *skb);
void rust_helper_udp_send_sw_csum(struct sk_buff *skb, __be32 saddr,
				  __be32 daddr, int len);
int rust_helper_udp_send_emit(struct sock *sk, struct sk_buff *skb);
bool rust_helper_udp_send_recverr(const struct sock *sk);
void rust_helper_udp_send_count_sndbuf(struct sock *sk);
void rust_helper_udp_send_count_datagram(struct sock *sk);
void rust_helper_udp_send_drop(struct sk_buff *skb);

void rust_helper_udp_hwcsum_offsets(const struct sk_buff *skb, int *offset,
				    int *len, bool *fragmented);
void rust_helper_udp_hwcsum_direct(struct sk_buff *skb, __be32 src, __be32 dst,
				   int len);
struct sk_buff *rust_helper_udp_skb_frag_list(const struct sk_buff *skb);
struct sk_buff *rust_helper_udp_skb_next(const struct sk_buff *skb);
__wsum rust_helper_udp_skb_frag_csum(const struct sk_buff *skb);
int rust_helper_udp_skb_frag_len(const struct sk_buff *skb);
__wsum rust_helper_udp_csum_add(__wsum a, __wsum b);
__wsum rust_helper_udp_skb_checksum(const struct sk_buff *skb, int offset,
				    int len, __wsum csum);
void rust_helper_udp_hwcsum_frags(struct sk_buff *skb, __be32 src, __be32 dst,
				  int len, __wsum csum);

void rust_helper_udp_set_csum_zero(struct sk_buff *skb);
bool rust_helper_udp_skb_is_gso(const struct sk_buff *skb);
void rust_helper_udp_set_csum_gso(struct sk_buff *skb, __be32 saddr,
				  __be32 daddr, int len);
void rust_helper_udp_set_csum_partial(struct sk_buff *skb, __be32 saddr,
				      __be32 daddr, int len);
void rust_helper_udp_set_csum_prepare(struct sk_buff *skb, __be32 saddr,
				      __be32 daddr, int len);

bool rust_helper_udp_send_pending(const struct sock *sk);
bool rust_helper_udp_send_corked(const struct sock *sk);
void rust_helper_udp_send_reset(struct sock *sk);
void rust_helper_udp_send_ip_flush(struct sock *sk);
struct flowi4 *rust_helper_udp_send_cork_flow(struct sock *sk);
struct inet_cork *rust_helper_udp_send_skb_cork(struct sock *sk);
struct sk_buff *rust_helper_udp_send_finish(struct sock *sk,
					    struct flowi4 *fl4);
struct sock *rust_helper_udp_send_socket_sk(const struct socket *sock);
void rust_helper_udp_send_lock(struct sock *sk);
void rust_helper_udp_send_unlock(struct sock *sk);

#ifdef CONFIG_UDP_SEND_STATE_KUNIT_TEST

bool rust_helper_udp_send_test_failure(unsigned int stage);
void rust_udp_send_test_fail_next(unsigned int stage);
void rust_udp_send_test_reset(void);
unsigned int rust_udp_send_test_failure_count(void);
void rust_helper_udp_send_test_event(unsigned int event);
unsigned int rust_udp_send_test_event_count(unsigned int event);

#endif

#endif /* CONFIG_RUST_UDP_SEND_STATE */

#endif /* _LINUX_UDP_SEND_STATE_RUST_H */
