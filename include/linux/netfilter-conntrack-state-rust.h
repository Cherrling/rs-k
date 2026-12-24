/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust netfilter connection-tracking state.
 */

#ifndef _LINUX_NETFILTER_CONNTRACK_STATE_RUST_H
#define _LINUX_NETFILTER_CONNTRACK_STATE_RUST_H

#include <linux/rculist_nulls.h>
#include <linux/skbuff.h>
#include <net/netfilter/nf_conntrack.h>
#include <net/netfilter/nf_conntrack_core.h>

#define RUST_NETFILTER_CONNTRACK_TEST_ENTRY_FIND 1
#define RUST_NETFILTER_CONNTRACK_TEST_ENTRY_TAKEN 2
#define RUST_NETFILTER_CONNTRACK_TEST_ENTRY_INSERT 3
#define RUST_NETFILTER_CONNTRACK_TEST_ENTRY_CONFIRM 4
#define RUST_NETFILTER_CONNTRACK_TEST_ENTRY_DELETE 5
#define RUST_NETFILTER_CONNTRACK_TEST_ENTRY_KILL 6
#define RUST_NETFILTER_CONNTRACK_TEST_ENTRY_COUNT 6

#define RUST_NETFILTER_CONNTRACK_TEST_STAGE_ENTRY 0
#define RUST_NETFILTER_CONNTRACK_TEST_STAGE_RETRY 1
#define RUST_NETFILTER_CONNTRACK_TEST_STAGE_DISPATCH 2
#define RUST_NETFILTER_CONNTRACK_TEST_STAGE_TRANSITION 3
#define RUST_NETFILTER_CONNTRACK_TEST_STAGE_CLEANUP 4
#define RUST_NETFILTER_CONNTRACK_TEST_STAGE_COMPLETE 5
#define RUST_NETFILTER_CONNTRACK_TEST_STAGE_COUNT 6

#define RUST_NETFILTER_CONNTRACK_TEST_TRACE_ENTRY 1
#define RUST_NETFILTER_CONNTRACK_TEST_TRACE_RETRY 2
#define RUST_NETFILTER_CONNTRACK_TEST_TRACE_DISPATCH 3
#define RUST_NETFILTER_CONNTRACK_TEST_TRACE_TRANSITION 4
#define RUST_NETFILTER_CONNTRACK_TEST_TRACE_CLEANUP 5
#define RUST_NETFILTER_CONNTRACK_TEST_TRACE_COMPLETE 6

#define RUST_NETFILTER_CONNTRACK_TEST_FORCE_NONE 0xffffffffu
#define RUST_NF_CT_MIN_CHAINLEN 50u
#define RUST_NF_CT_RANDOM_CHAINLEN 30u

enum rust_nf_conntrack_stat {
	RUST_NF_CT_STAT_SEARCH_RESTART,
	RUST_NF_CT_STAT_FOUND,
	RUST_NF_CT_STAT_INSERT,
	RUST_NF_CT_STAT_CHAINTOOLONG,
	RUST_NF_CT_STAT_INSERT_FAILED,
	RUST_NF_CT_STAT_CLASH_RESOLVE,
	RUST_NF_CT_STAT_DROP,
	RUST_NF_CT_STAT_COUNT,
};

#ifdef CONFIG_RUST_NETFILTER_CONNTRACK_STATE

void rust_helper_nf_ct_rcu_lock(void);
void rust_helper_nf_ct_rcu_unlock(void);
void rust_helper_nf_ct_bh_disable(void);
void rust_helper_nf_ct_bh_enable(void);
unsigned int rust_helper_nf_ct_generation_begin(void);
bool rust_helper_nf_ct_double_lock(unsigned int h1, unsigned int h2,
				   unsigned int sequence);
void rust_helper_nf_ct_double_unlock(unsigned int h1, unsigned int h2);
unsigned int rust_helper_nf_ct_random_below(unsigned int upper_bound);
void rust_helper_nf_ct_acquire_after_ctrl_dep(void);
void rust_helper_nf_ct_mb_before_atomic(void);
void rust_helper_nf_ct_smp_wmb(void);
void rust_helper_nf_ct_warn_confirmed(void);
void rust_nf_ct_state_gc_expired(struct nf_conn *ct);

void rust_helper_nf_ct_get_ht(struct hlist_nulls_head **hash,
			      unsigned int *size);
struct hlist_nulls_head *
rust_helper_nf_ct_hash_at(struct hlist_nulls_head *hash, unsigned int index);
struct hlist_nulls_node *
rust_helper_nf_ct_hash_first(const struct hlist_nulls_head *head);
struct hlist_nulls_node *
rust_helper_nf_ct_hash_next(const struct hlist_nulls_node *node);
bool rust_helper_nf_ct_hash_is_nulls(const struct hlist_nulls_node *node);
unsigned long
rust_helper_nf_ct_hash_nulls_value(const struct hlist_nulls_node *node);
struct nf_conntrack_tuple_hash *
rust_helper_nf_ct_hash_from_node(const struct hlist_nulls_node *node);
struct nf_conn *
rust_helper_nf_ct_from_hash(const struct nf_conntrack_tuple_hash *hash);

u32 rust_helper_nf_ct_raw_hash(const struct nf_conntrack_tuple *tuple,
			       unsigned int zone_id, const struct net *net);
u32 rust_helper_nf_ct_saved_raw_hash(const struct nf_conn *ct);
struct net *rust_helper_nf_ct_net(const struct nf_conn *ct);
const struct nf_conntrack_zone *
rust_helper_nf_ct_zone(const struct nf_conn *ct);
const struct nf_conntrack_tuple *
rust_helper_nf_ct_tuple(const struct nf_conn *ct, unsigned int direction);
unsigned int rust_helper_nf_ct_zone_id(const struct nf_conntrack_zone *zone,
				       unsigned int direction);
bool rust_helper_nf_ct_tuple_equal(const struct nf_conntrack_tuple *left,
				   const struct nf_conntrack_tuple *right);
bool rust_helper_nf_ct_zone_equal(const struct nf_conn *ct,
				  const struct nf_conntrack_zone *zone,
				  unsigned int direction);
bool rust_helper_nf_ct_key_equal(const struct nf_conntrack_tuple_hash *hash,
				 const struct nf_conntrack_tuple *tuple,
				 const struct nf_conntrack_zone *zone,
				 const struct net *net);
bool rust_helper_nf_ct_match(const struct nf_conn *left,
			     const struct nf_conn *right);
bool rust_helper_nf_ct_match_reverse(const struct nf_conn *left,
				     const struct nf_conn *right);
bool rust_helper_nf_ct_allow_clash(const struct nf_conn *ct);
bool rust_helper_nf_ct_has_master(const struct nf_conn *ct);
bool rust_helper_nf_ct_has_helper(const struct nf_conn *ct);

bool rust_helper_nf_ct_ref_inc_not_zero(struct nf_conn *ct);
void rust_helper_nf_ct_ref_inc(struct nf_conn *ct);
void rust_helper_nf_ct_ref_set(struct nf_conn *ct, unsigned int value);
void rust_helper_nf_ct_put(struct nf_conn *ct);
bool rust_helper_nf_ct_is_expired(const struct nf_conn *ct);
bool rust_helper_nf_ct_is_confirmed(const struct nf_conn *ct);
bool rust_helper_nf_ct_is_dying(const struct nf_conn *ct);
bool rust_helper_nf_ct_test_and_set_status_bit(struct nf_conn *ct,
					       unsigned int bit);
void rust_helper_nf_ct_or_status_bits(struct nf_conn *ct, unsigned long bits);
u32 rust_helper_nf_ct_timeout_get(const struct nf_conn *ct);
void rust_helper_nf_ct_timeout_set(struct nf_conn *ct, u32 timeout);
u32 rust_helper_nf_ct_time_stamp(void);
u32 rust_helper_nf_ct_hz(void);
void rust_helper_nf_ct_tstamp_start(struct nf_conn *ct);
void rust_helper_nf_ct_tstamp_stop(struct nf_conn *ct);

struct nf_conn *rust_helper_nf_ct_skb_get(const struct sk_buff *skb,
					  enum ip_conntrack_info *ctinfo);
void rust_helper_nf_ct_skb_set(struct sk_buff *skb, struct nf_conn *ct,
			       enum ip_conntrack_info ctinfo);
void rust_helper_nf_ct_skb_reset(struct sk_buff *skb);
unsigned int rust_helper_nf_ct_skb_len(const struct sk_buff *skb);
unsigned int rust_helper_nf_ct_ctinfo_dir(enum ip_conntrack_info ctinfo);

void rust_helper_nf_ct_hash_add_head(struct nf_conn *ct, unsigned int direction,
				     struct hlist_nulls_head *head);
void rust_helper_nf_ct_hash_add_fake(struct nf_conn *ct,
				     unsigned int direction);
void rust_helper_nf_ct_hash_del(struct nf_conn *ct, unsigned int direction);
void rust_helper_nf_ct_remove_expectations(struct nf_conn *ct);

void rust_helper_nf_ct_acct_merge(struct nf_conn *ct,
				  enum ip_conntrack_info ctinfo,
				  const struct nf_conn *loser_ct);
void rust_helper_nf_ct_acct_update(struct nf_conn *ct, unsigned int direction,
				   unsigned int bytes);
void rust_helper_nf_ct_stat_add(struct net *net,
				enum rust_nf_conntrack_stat stat, int value);
void rust_helper_nf_ct_helper_destroy(struct nf_conn *ct);
int rust_helper_nf_ct_event_report(struct nf_conn *ct, u32 portid, int report);
void rust_helper_nf_ct_event_cache_helper(struct nf_conn *ct);
void rust_helper_nf_ct_event_cache_new(struct nf_conn *ct, bool related);
void rust_helper_nf_ct_add_dying_list(struct nf_conn *ct);
void rust_helper_nf_ct_ecache_work_fail(struct net *net);
void rust_helper_nf_ct_ecache_work_sent(struct net *net);
bool rust_helper_nf_ct_ecache_dwork_pending(const struct net *net);

#ifdef CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST

void rust_nf_ct_test_reset(void);
void rust_nf_ct_test_scope(bool isolated);
void rust_nf_ct_test_capture(bool active);
void rust_nf_ct_test_suppress_warn(bool active);
void rust_nf_ct_test_force_chain_limit(unsigned int limit);
void rust_nf_ct_test_force_delete_failure(bool active);
unsigned int rust_nf_ct_test_failure_count(void);
unsigned int rust_nf_ct_test_count(unsigned int entry, unsigned int stage);
unsigned int rust_nf_ct_test_trace_count(void);
unsigned int rust_nf_ct_test_trace_at(unsigned int index);

#endif /* CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST */
#endif /* CONFIG_RUST_NETFILTER_CONNTRACK_STATE */

#ifdef CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST

void nf_conntrack_state_test_prepare_confirm(struct nf_conn *ct);

#endif /* CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST */

#endif /* _LINUX_NETFILTER_CONNTRACK_STATE_RUST_H */
