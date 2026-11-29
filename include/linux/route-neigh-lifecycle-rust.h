/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for native Rust route-destination and neighbour lifecycle.
 */

#ifndef _LINUX_ROUTE_NEIGH_LIFECYCLE_RUST_H
#define _LINUX_ROUTE_NEIGH_LIFECYCLE_RUST_H

#include <linux/types.h>

struct dst_entry;
struct dst_ops;
struct hlist_head;
struct neigh_hash_table;
struct neigh_parms;
struct neigh_table;
struct neighbour;
struct net_device;
struct rcu_head;
struct sk_buff;

typedef void (*rust_route_neigh_rcu_callback)(struct rcu_head *head);

#define RUST_NEIGH_STAT_LOOKUP			0
#define RUST_NEIGH_STAT_HIT			1
#define RUST_NEIGH_STAT_DESTROY			2
#define RUST_NEIGH_STAT_UNRES_DISCARD		3

#define RUST_ROUTE_NEIGH_TEST_FAIL_DST_ALLOC	1

#ifdef CONFIG_RUST_ROUTE_NEIGH_LIFECYCLE

void dst_init(struct dst_entry *dst, struct dst_ops *ops,
	      struct net_device *dev, int initial_obsolete,
	      unsigned short flags);
void *dst_alloc(struct dst_ops *ops, struct net_device *dev,
		int initial_obsolete, unsigned short flags);
void dst_dev_put(struct dst_entry *dst);
void dst_release(struct dst_entry *dst);
void dst_release_immediate(struct dst_entry *dst);

struct neighbour *neigh_lookup(struct neigh_table *tbl, const void *pkey,
			       struct net_device *dev);
void neigh_destroy(struct neighbour *neigh);
int __neigh_event_send(struct neighbour *neigh, struct sk_buff *skb,
		       const bool immediate_ok);
int neigh_resolve_output(struct neighbour *neigh, struct sk_buff *skb);

bool rust_helper_route_dst_should_gc(struct dst_ops *ops, u16 flags);
void rust_helper_route_dst_gc(struct dst_ops *ops);
struct dst_entry *rust_helper_route_dst_alloc(struct dst_ops *ops);
struct net_device *rust_helper_route_dst_dev(struct dst_entry *dst);
void rust_helper_route_dst_set_dev(struct dst_entry *dst,
				   struct net_device *dev);
void rust_helper_route_dst_init_metrics(struct dst_entry *dst);
void rust_helper_route_dst_init_variant(struct dst_entry *dst);
void rust_helper_route_dst_set_discard(struct dst_entry *dst);
void rust_helper_route_dst_init_ref(struct dst_entry *dst);
void rust_helper_route_dst_init_lists(struct dst_entry *dst);
unsigned long rust_helper_route_jiffies(void);
unsigned long rust_helper_route_hz(void);
void rust_helper_route_dst_entries_add(struct dst_ops *ops, int delta);
void rust_helper_route_dst_memory_barrier(void);
struct dst_entry *rust_helper_route_dst_child(struct dst_entry *dst);
void rust_helper_route_dst_netdev_put(struct dst_entry *dst);
void rust_helper_route_dst_lwtstate_put(struct dst_entry *dst);
void rust_helper_route_dst_metadata_free(struct dst_entry *dst);
void rust_helper_route_dst_free(struct dst_entry *dst);
bool rust_helper_route_dst_rcuref_put(struct dst_entry *dst);
void rust_helper_route_dst_metadata_cache_reset(struct dst_entry *dst);
void rust_helper_route_dst_call_rcu(struct dst_entry *dst,
				    rust_route_neigh_rcu_callback callback);
struct dst_entry *rust_helper_route_dst_from_rcu(struct rcu_head *head);
void rust_helper_route_dst_dev_blackhole(struct dst_entry *dst);

void rust_helper_route_neigh_rcu_read_lock(void);
void rust_helper_route_neigh_rcu_read_unlock(void);
void rust_helper_route_neigh_stat_inc(struct neigh_table *tbl,
				      unsigned int stat);
struct neigh_hash_table *
rust_helper_route_neigh_hash_table(struct neigh_table *tbl);
unsigned int rust_helper_route_neigh_hash_shift(const struct neigh_hash_table *nht);
u32 rust_helper_route_neigh_hash(struct neigh_table *tbl, const void *pkey,
				 const struct net_device *dev,
				 struct neigh_hash_table *nht);
const struct hlist_head *
rust_helper_route_neigh_bucket(const struct neigh_hash_table *nht,
			       unsigned int index);
struct neighbour *
rust_helper_route_neigh_bucket_first(const struct hlist_head *bucket);
struct neighbour *rust_helper_route_neigh_hash_next(const struct neighbour *neigh);
struct net_device *rust_helper_route_neigh_dev(const struct neighbour *neigh);
bool rust_helper_route_neigh_key_eq(const struct neigh_table *tbl,
				    const struct neighbour *neigh,
				    const void *pkey);
bool rust_helper_route_neigh_hold(struct neighbour *neigh);
void rust_helper_route_neigh_release(struct neighbour *neigh);

void rust_helper_route_neigh_write_lock_bh(struct neighbour *neigh);
void rust_helper_route_neigh_write_unlock_bh(struct neighbour *neigh);
void rust_helper_route_neigh_write_lock(struct neighbour *neigh);
void rust_helper_route_neigh_write_unlock(struct neighbour *neigh);
bool rust_helper_route_neigh_del_timer(struct neighbour *neigh);
void rust_helper_route_neigh_add_timer(struct neighbour *neigh,
				       unsigned long expires);
void rust_helper_route_neigh_probe(struct neighbour *neigh);
void rust_helper_route_neigh_warn_alive(struct neighbour *neigh);
void rust_helper_route_neigh_impossible_event(void);
void rust_helper_route_neigh_purge_queue(struct neighbour *neigh);
void rust_helper_route_neigh_call_destroy(struct neighbour *neigh);
void rust_helper_route_neigh_parms_put(struct neighbour *neigh);
void rust_helper_route_neigh_netdev_put(struct neighbour *neigh);
void rust_helper_route_neigh_entries_dec(struct neighbour *neigh);
void rust_helper_route_neigh_free_rcu(struct neighbour *neigh);
int rust_helper_route_neigh_parm(const struct neigh_parms *parms,
				 unsigned int index);
void rust_helper_route_neigh_set_probes(struct neighbour *neigh, int value);
void rust_helper_route_neigh_set_updated(struct neighbour *neigh,
					 unsigned long value);
void rust_helper_route_neigh_drop(struct sk_buff *skb, unsigned int reason);
unsigned int rust_helper_route_neigh_arp_queue_len(const struct neighbour *neigh);
void rust_helper_route_neigh_arp_queue_len_set(struct neighbour *neigh,
					       unsigned int value);
struct sk_buff *rust_helper_route_neigh_arp_queue_dequeue(struct neighbour *neigh);
void rust_helper_route_neigh_arp_queue_tail(struct neighbour *neigh,
					    struct sk_buff *skb);
unsigned int rust_helper_route_neigh_skb_truesize(const struct sk_buff *skb);
void rust_helper_route_neigh_skb_dst_force(struct sk_buff *skb);
void rust_helper_route_neigh_local_bh_enable(void);
void rust_helper_route_neigh_trace_event_done(struct neighbour *neigh, int rc);
void rust_helper_route_neigh_trace_event_dead(struct neighbour *neigh, int rc);
bool rust_helper_route_neigh_hh_init_needed(const struct neighbour *neigh);
void rust_helper_route_neigh_hh_init(struct neighbour *neigh);
int rust_helper_route_neigh_fill_header(struct neighbour *neigh,
					struct sk_buff *skb);
int rust_helper_route_neigh_queue_xmit(struct neighbour *neigh,
				       struct sk_buff *skb);

#ifdef CONFIG_ROUTE_NEIGH_LIFECYCLE_KUNIT_TEST

bool rust_helper_route_neigh_test_failure(unsigned int stage);
void rust_route_neigh_test_fail_next(unsigned int stage);
void rust_route_neigh_test_reset(void);
unsigned int rust_route_neigh_test_failure_count(void);

#endif

#endif /* CONFIG_RUST_ROUTE_NEIGH_LIFECYCLE */

#endif /* _LINUX_ROUTE_NEIGH_LIFECYCLE_RUST_H */
