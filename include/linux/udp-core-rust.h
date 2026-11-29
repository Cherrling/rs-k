/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust UDP socket and datagram flow control.
 */

#ifndef _LINUX_UDP_CORE_RUST_H
#define _LINUX_UDP_CORE_RUST_H

#include <linux/net.h>
#include <linux/skbuff.h>
#include <linux/types.h>
#include <net/dst.h>
#include <net/sock.h>
#include <net/udp.h>

struct udp_hslot;
struct udp_prod_queue;
struct udp_table;

#define RUST_UDP_PORTS_PER_CHAIN (65536 / UDP_HTABLE_SIZE_MIN_PERNET)
#define RUST_UDP_BITMAP_WORDS (RUST_UDP_PORTS_PER_CHAIN / BITS_PER_LONG)

#define RUST_UDP_STAT_CSUMERRORS 0
#define RUST_UDP_STAT_INERRORS 1
#define RUST_UDP_STAT_NOPORTS 2

#define RUST_UDP_TEST_FAIL_ENQUEUE 1

#define RUST_UDP_EVENT_RCV 0
#define RUST_UDP_EVENT_NO_HEADER 1
#define RUST_UDP_EVENT_SHORT 2
#define RUST_UDP_EVENT_CSUM 3
#define RUST_UDP_EVENT_STOLEN 4
#define RUST_UDP_EVENT_MCAST 5
#define RUST_UDP_EVENT_LOOKUP 6
#define RUST_UDP_EVENT_NO_SOCKET 7
#define RUST_UDP_EVENT_DROPPED 8
#define RUST_UDP_EVENT_ENQUEUE_DROP 9
#define RUST_UDP_EVENT_QUEUED 10
#define RUST_UDP_EVENT_MAX 11

#ifdef CONFIG_RUST_UDP_CORE

int udp_lib_get_port(struct sock *sk, unsigned short snum,
		     unsigned int hash2_nulladdr);

void udp4_hash4(struct sock *sk);
struct sock *__udp4_lib_lookup(const struct net *net, __be32 saddr,
			       __be16 sport, __be32 daddr, __be16 dport,
			       int dif, int sdif, struct sk_buff *skb);
struct sock *udp4_lib_lookup_skb(const struct sk_buff *skb, __be16 sport,
				 __be16 dport);
#if IS_ENABLED(CONFIG_NF_TPROXY_IPV4) || IS_ENABLED(CONFIG_NF_SOCKET_IPV4)
struct sock *udp4_lib_lookup(const struct net *net, __be32 saddr, __be16 sport,
			     __be32 daddr, __be16 dport, int dif);
#endif

bool udp_sk_rx_dst_set(struct sock *sk, struct dst_entry *dst);
int __udp_enqueue_schedule_skb(struct sock *sk, struct sk_buff *skb);
void udp_skb_destructor(struct sock *sk, struct sk_buff *skb);
void udp_destruct_common(struct sock *sk);
struct sk_buff *__skb_recv_udp(struct sock *sk, unsigned int flags, int *off,
			       int *err);
int udp_rcv(struct sk_buff *skb);

struct udp_table *rust_helper_udp_table(struct sock *sk);
const struct net *rust_helper_udp_net(const struct sock *sk);
const struct net *rust_helper_udp_skb_net(const struct sk_buff *skb);
unsigned int rust_helper_udp_table_mask(const struct udp_table *table);
unsigned int rust_helper_udp_table_log(const struct udp_table *table);
void rust_helper_udp_local_port_range(struct sock *sk, int *low, int *high);
u32 rust_helper_udp_random_u32(void);
unsigned int rust_helper_udp_reciprocal_scale(u32 value, u32 range);
struct udp_hslot *rust_helper_udp_hashslot(struct udp_table *table,
					   const struct net *net,
					   unsigned short port);
struct udp_hslot *rust_helper_udp_hashslot2(struct udp_table *table,
					    unsigned int hash);
void rust_helper_udp_hslot_lock_bh(struct udp_hslot *slot);
void rust_helper_udp_hslot_unlock_bh(struct udp_hslot *slot);
unsigned int rust_helper_udp_hslot_count(const struct udp_hslot *slot);
bool rust_helper_udp_lport_inuse(const struct net *net, unsigned short port,
				 const struct udp_hslot *slot, struct sock *sk);
void rust_helper_udp_lport_bitmap(const struct net *net, unsigned short port,
				  const struct udp_hslot *slot, struct sock *sk,
				  unsigned long *bitmap);
bool rust_helper_udp_bitmap_test(const unsigned long *bitmap, unsigned int bit);
bool rust_helper_udp_local_reserved_port(const struct net *net,
					 unsigned short port);
void rust_helper_udp_cond_resched(void);
bool rust_helper_udp_hash2_on_bind(const struct sock *sk);
bool rust_helper_udp_lport_inuse2(const struct net *net, unsigned short port,
				  struct udp_hslot *slot2, struct sock *sk);
unsigned int rust_helper_udp_portaddr_hash(const struct sock *sk);
int rust_helper_udp_finish_port(struct sock *sk, unsigned short port,
				struct udp_hslot *slot);

struct udp_hslot *
rust_helper_udp_hashslot_for_port(const struct net *net,
				  const struct udp_table *table, __be32 address,
				  unsigned short port);
bool rust_helper_udp_has_hash4(const struct udp_hslot *slot2);
struct sock *rust_helper_udp_lookup4_raw(const struct net *net, __be32 saddr,
					 __be16 sport, __be32 daddr,
					 unsigned int hnum, int dif, int sdif,
					 struct udp_table *table);
struct sock *rust_helper_udp_lookup2_raw(const struct net *net, __be32 saddr,
					 __be16 sport, __be32 daddr,
					 unsigned int hnum, int dif, int sdif,
					 struct udp_hslot *slot2,
					 struct sk_buff *skb);
struct sock *rust_helper_udp_lookup1_raw(const struct net *net, __be32 saddr,
					 __be16 sport, __be32 daddr,
					 unsigned int hnum, int dif, int sdif,
					 const struct udp_table *table);
struct sock *rust_helper_udp_lookup_bpf(const struct net *net,
					struct sk_buff *skb, __be32 saddr,
					__be16 sport, __be32 daddr,
					unsigned int hnum, int dif);
bool rust_helper_udp_sock_is_error(const struct sock *sk);
bool rust_helper_udp_sock_is_established(const struct sock *sk);
struct sock *rust_helper_udp_lookup_acquire(struct sock *sk);
void rust_helper_udp_lookup_skb_tuple(const struct sk_buff *skb, __be16 sport,
				      __be16 dport, const struct net **net,
				      __be32 *saddr, __be32 *daddr, int *dif,
				      int *sdif);
void rust_helper_udp_skb_iif_sdif(const struct sk_buff *skb, int *dif,
				  int *sdif);
bool rust_helper_udp4_hash4_required(struct sock *sk);
u32 rust_helper_udp4_hash4_value(struct sock *sk);
void rust_helper_udp_lib_hash4(struct sock *sk, u16 hash);

bool rust_helper_udp_dst_hold_safe(struct dst_entry *dst);
struct dst_entry *rust_helper_udp_rx_dst_swap(struct sock *sk,
					      struct dst_entry *dst);

int rust_helper_udp_skb_raw_truesize(const struct sk_buff *skb);
int rust_helper_udp_skb_truesize(struct sk_buff *skb);
unsigned int rust_helper_udp_receive_limit(const struct sock *sk);
unsigned int rust_helper_udp_socket_rmem(const struct sock *sk);
struct udp_prod_queue *rust_helper_udp_prod_queue(struct sock *sk);
unsigned int rust_helper_udp_prod_rmem(const struct udp_prod_queue *queue);
void rust_helper_udp_condense_skb(struct sk_buff *skb);
void rust_helper_udp_set_skb_scratch(struct sk_buff *skb);
bool rust_helper_udp_prod_add(struct udp_prod_queue *queue,
			      struct sk_buff *skb);
int rust_helper_udp_receive_dropcount(struct sock *sk);
void rust_helper_udp_receive_lock(struct sock *sk);
void rust_helper_udp_receive_unlock(struct sock *sk);
struct sk_buff *rust_helper_udp_llist_detach(struct udp_prod_queue *queue);
struct sk_buff *rust_helper_udp_llist_next(const struct sk_buff *skb);
void rust_helper_udp_skb_set_next(struct sk_buff *skb, struct sk_buff *next);
int rust_helper_udp_rmem_schedule(struct sock *sk, int size);
void rust_helper_udp_forward_alloc_add(struct sock *sk, int size);
void rust_helper_udp_queue_tail(struct sock *sk, struct sk_buff *skb,
				int dropcount);
void rust_helper_udp_receive_rmem_add(struct udp_prod_queue *queue,
				      unsigned int size);
void rust_helper_udp_socket_rmem_add(struct sock *sk, unsigned int size);
void rust_helper_udp_receive_wake(struct sock *sk, int count);
void rust_helper_udp_drop_batch(struct sock *sk, struct sk_buff *list);
void rust_helper_udp_prod_rmem_sub(struct udp_prod_queue *queue,
				   unsigned int size);
void rust_helper_udp_drops_inc(struct sock *sk);

void rust_helper_udp_splice_reader(struct sock *sk);
struct sk_buff *rust_helper_udp_dequeue_reader(struct sock *sk);
void rust_helper_udp_free_receive_skb(struct sk_buff *skb);
void rust_helper_udp_rmem_release(struct sock *sk, unsigned int size,
				  int partial, bool queue_lock_held);
void rust_helper_udp_free_prod_queue(struct sock *sk);
void rust_helper_udp_skb_prefetch(struct sk_buff *skb);
void rust_helper_udp_skb_dtor_locked(struct sock *sk, struct sk_buff *skb);

struct sk_buff_head *rust_helper_udp_reader_queue(struct sock *sk);
struct sk_buff_head *rust_helper_udp_receive_queue(struct sock *sk);
long rust_helper_udp_receive_timeo(struct sock *sk, unsigned int flags);
int rust_helper_udp_sock_error(struct sock *sk);
void rust_helper_udp_reader_lock_bh(struct sock *sk);
void rust_helper_udp_reader_unlock_bh(struct sock *sk);
struct sk_buff *rust_helper_udp_try_recv(struct sock *sk, unsigned int flags,
					 int *off, int *err);
bool rust_helper_udp_receive_queue_empty(struct sock *sk);
void rust_helper_udp_receive_lock_plain(struct sock *sk);
void rust_helper_udp_receive_unlock_plain(struct sock *sk);
void rust_helper_udp_splice_receive_reader(struct sock *sk);
bool rust_helper_udp_can_busy_loop(struct sock *sk);
void rust_helper_udp_busy_loop(struct sock *sk, bool nonblock);
bool rust_helper_udp_wait_more(struct sock *sk, int *error, long *timeo);

bool rust_helper_udp_may_pull(struct sk_buff *skb, unsigned int len);
unsigned int rust_helper_udp_header_info(struct sk_buff *skb, __be32 *saddr,
					 __be32 *daddr, __be16 *sport,
					 __be16 *dport);
unsigned int rust_helper_udp_skb_len(const struct sk_buff *skb);
int rust_helper_udp_trim(struct sk_buff *skb, unsigned int len);
int rust_helper_udp_csum_init(struct sk_buff *skb);
struct sock *rust_helper_udp_steal_sock(const struct net *net,
					struct sk_buff *skb, __be32 saddr,
					__be16 sport, __be32 daddr,
					__be16 dport, bool *refcounted);
struct dst_entry *rust_helper_udp_skb_dst(struct sk_buff *skb);
bool rust_helper_udp_rt_multicast(struct sk_buff *skb);
int rust_helper_udp_multicast_deliver(const struct net *net,
				      struct sk_buff *skb, __be32 saddr,
				      __be32 daddr);
int rust_helper_udp_unicast_deliver(struct sock *sk, struct sk_buff *skb);
bool rust_helper_udp_no_socket_policy(struct sk_buff *skb);
void rust_helper_udp_netfilter_reset(struct sk_buff *skb);
bool rust_helper_udp_checksum_complete(struct sk_buff *skb);
void rust_helper_udp_inc_stats(const struct net *net, unsigned int stat);
void rust_helper_udp_no_port(const struct net *net, struct sk_buff *skb);
void rust_helper_udp_sock_put(struct sock *sk);
void rust_helper_udp_log_short_packet(const struct sk_buff *skb, __be32 saddr,
				      __be16 sport, unsigned int ulen,
				      __be32 daddr, __be16 dport);
void rust_helper_udp_log_checksum(const struct sk_buff *skb, __be32 saddr,
				  __be16 sport, __be32 daddr, __be16 dport,
				  unsigned int ulen);

#ifdef CONFIG_UDP_CORE_KUNIT_TEST

bool rust_helper_udp_test_failure(unsigned int stage);
void rust_udp_test_fail_next(unsigned int stage);
void rust_udp_test_reset(void);
unsigned int rust_udp_test_failure_count(void);
void rust_helper_udp_test_event(unsigned int event);
unsigned int rust_udp_test_event_count(unsigned int event);

#endif

#endif /* CONFIG_RUST_UDP_CORE */

#endif /* _LINUX_UDP_CORE_RUST_H */
