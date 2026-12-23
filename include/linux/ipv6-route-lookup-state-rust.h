/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_IPV6_ROUTE_LOOKUP_STATE_RUST_H
#define _LINUX_IPV6_ROUTE_LOOKUP_STATE_RUST_H

#include <linux/types.h>
#include <linux/uidgid.h>

struct dst_entry;
struct fib6_info;
struct fib6_nh;
struct fib6_node;
struct fib6_result;
struct fib6_table;
struct flow_keys;
struct flowi6;
struct in6_addr;
struct ip_tunnel_info;
struct ipv6hdr;
struct net;
struct net_device;
struct rt6_info;
struct sk_buff;
struct sock;

#define RUST_IPV6_ROUTE_LOOKUP_FLAG_IFACE 0x00000001
#define RUST_IPV6_ROUTE_LOOKUP_FLAG_REACHABLE 0x00000002
#define RUST_IPV6_ROUTE_LOOKUP_FLAG_HAS_SADDR 0x00000004
#define RUST_IPV6_ROUTE_LOOKUP_FLAG_IGNORE_LINKSTATE 0x00000040
#define RUST_IPV6_ROUTE_LOOKUP_FLAG_DST_NOREF 0x00000080

#define RUST_IPV6_ROUTE_TUNNEL_INFO_TX 0x01

#define RUST_IPV6_ROUTE_TEST_STAGE_ENTRY 0
#define RUST_IPV6_ROUTE_TEST_STAGE_PROGRESS 1
#define RUST_IPV6_ROUTE_TEST_STAGE_ROLLBACK 2
#define RUST_IPV6_ROUTE_TEST_STAGE_COMPLETE 3
#define RUST_IPV6_ROUTE_TEST_STAGE_COUNT 4

#define RUST_IPV6_ROUTE_TEST_ENTRY_ALLOC 1
#define RUST_IPV6_ROUTE_TEST_ENTRY_POL_LOOKUP 2
#define RUST_IPV6_ROUTE_TEST_ENTRY_ROUTE_LOOKUP 3
#define RUST_IPV6_ROUTE_TEST_ENTRY_RT6_LOOKUP 4
#define RUST_IPV6_ROUTE_TEST_ENTRY_POL_ROUTE 5
#define RUST_IPV6_ROUTE_TEST_ENTRY_POL_INPUT 6
#define RUST_IPV6_ROUTE_TEST_ENTRY_INPUT_LOOKUP 7
#define RUST_IPV6_ROUTE_TEST_ENTRY_ROUTE_INPUT 8
#define RUST_IPV6_ROUTE_TEST_ENTRY_POL_OUTPUT 9
#define RUST_IPV6_ROUTE_TEST_ENTRY_OUTPUT_FLAGS 10
#define RUST_IPV6_ROUTE_TEST_ENTRY_PMTU_INTERNAL 11
#define RUST_IPV6_ROUTE_TEST_ENTRY_UPDATE_PMTU 12
#define RUST_IPV6_ROUTE_TEST_ENTRY_REDIRECT 13
#define RUST_IPV6_ROUTE_TEST_ENTRY_COUNT 13

#define RUST_IPV6_ROUTE_TEST_TRACE_RCU_LOCK 1
#define RUST_IPV6_ROUTE_TEST_TRACE_RCU_UNLOCK 2
#define RUST_IPV6_ROUTE_TEST_TRACE_ALLOC 3
#define RUST_IPV6_ROUTE_TEST_TRACE_ALLOC_DONE 4
#define RUST_IPV6_ROUTE_TEST_TRACE_LOOKUP_NODE 5
#define RUST_IPV6_ROUTE_TEST_TRACE_LOOKUP_CACHE 6
#define RUST_IPV6_ROUTE_TEST_TRACE_LOOKUP_CREATE 7
#define RUST_IPV6_ROUTE_TEST_TRACE_ROUTE_POL 8
#define RUST_IPV6_ROUTE_TEST_TRACE_ROUTE_CACHE 9
#define RUST_IPV6_ROUTE_TEST_TRACE_ROUTE_PCPU 10
#define RUST_IPV6_ROUTE_TEST_TRACE_INPUT_LOOKUP 11
#define RUST_IPV6_ROUTE_TEST_TRACE_INPUT_FLOW 12
#define RUST_IPV6_ROUTE_TEST_TRACE_INPUT_DST 13
#define RUST_IPV6_ROUTE_TEST_TRACE_OUTPUT_FLOW 14
#define RUST_IPV6_ROUTE_TEST_TRACE_OUTPUT_HOLD 15
#define RUST_IPV6_ROUTE_TEST_TRACE_PMTU 16
#define RUST_IPV6_ROUTE_TEST_TRACE_PMTU_CACHE 17
#define RUST_IPV6_ROUTE_TEST_TRACE_REDIRECT 18
#define RUST_IPV6_ROUTE_TEST_TRACE_REDIRECT_WRITE 19
#define RUST_IPV6_ROUTE_TEST_TRACE_SELECT 20

#ifdef CONFIG_RUST_IPV6_ROUTE_LOOKUP_STATE

/*
 * These formerly static route callbacks become direct Rust definitions.
 * Fallback builds keep their original C definitions.
 */
struct rt6_info *ip6_pol_route_lookup(struct net *net, struct fib6_table *table,
				      struct flowi6 *fl6,
				      const struct sk_buff *skb, int flags);
struct rt6_info *ip6_pol_route_input(struct net *net, struct fib6_table *table,
				     struct flowi6 *fl6,
				     const struct sk_buff *skb, int flags);
struct rt6_info *ip6_pol_route_output(struct net *net, struct fib6_table *table,
				      struct flowi6 *fl6,
				      const struct sk_buff *skb, int flags);
void __ip6_rt_update_pmtu(struct dst_entry *dst, const struct sock *sk,
			  const struct ipv6hdr *iph, u32 mtu,
			  bool confirm_neigh);

void rust_helper_ipv6_route_rcu_read_lock(void);
void rust_helper_ipv6_route_rcu_read_unlock(void);
bool rust_helper_ipv6_route_dst_hold_safe(struct dst_entry *dst);
void rust_helper_ipv6_route_dst_hold(struct dst_entry *dst);
void rust_helper_ipv6_route_dst_release(struct dst_entry *dst);
void rust_helper_ipv6_route_dst_release_immediate(struct dst_entry *dst);
void rust_helper_ipv6_route_dst_use_noref(struct dst_entry *dst,
					  unsigned long tstamp);
unsigned long rust_helper_ipv6_route_jiffies(void);
struct dst_entry *rust_helper_ipv6_route_dst_alloc(struct net *net,
						   struct net_device *dev,
						   int flags);
void rust_helper_ipv6_route_rt6_info_init(struct rt6_info *rt);
void rust_helper_ipv6_route_rt6_stat_alloc(struct net *net);
struct rt6_info *rust_helper_ipv6_route_rt6_null(struct net *net);
struct fib6_info *rust_helper_ipv6_route_fib6_null(struct net *net);
struct net *rust_helper_ipv6_route_dev_net(const struct net_device *dev);
struct rt6_info *rust_helper_ipv6_route_dst_to_rt6(struct dst_entry *dst);
bool rust_helper_ipv6_route_dst_is_uncached(const struct dst_entry *dst);
void rust_helper_ipv6_route_validate_pol_noref(int flags);
int rust_helper_ipv6_route_net_forwarding(const struct net *net);
void rust_helper_ipv6_route_local_bh_disable(void);
void rust_helper_ipv6_route_local_bh_enable(void);
struct fib6_node *
rust_helper_ipv6_route_fib6_node_lookup(struct fib6_table *table,
					const struct in6_addr *daddr,
					const struct in6_addr *saddr);
struct fib6_info *
rust_helper_ipv6_route_fib6_node_leaf(const struct fib6_node *node);
struct fib6_node *rust_helper_ipv6_route_fib6_backtrack(struct fib6_node *node,
							struct in6_addr *saddr);
void rust_helper_ipv6_route_fib6_device_match(struct net *net,
					      struct fib6_result *res,
					      const struct in6_addr *saddr,
					      int oif, int flags);
void rust_helper_ipv6_route_fib6_select_path(
	const struct net *net, struct fib6_result *res, struct flowi6 *fl6,
	int oif, bool have_oif_match, const struct sk_buff *skb, int strict);
int rust_helper_ipv6_route_fib6_table_lookup(struct net *net,
					     struct fib6_table *table, int oif,
					     struct flowi6 *fl6,
					     struct fib6_result *res,
					     int strict);
struct dst_entry *rust_helper_ipv6_route_fib6_rule_lookup_lookup(
	struct net *net, struct flowi6 *fl6, const struct sk_buff *skb,
	int flags);
struct dst_entry *rust_helper_ipv6_route_fib6_rule_lookup_input(
	struct net *net, struct flowi6 *fl6, const struct sk_buff *skb,
	int flags);
struct dst_entry *rust_helper_ipv6_route_fib6_rule_lookup_output(
	struct net *net, struct flowi6 *fl6, const struct sk_buff *skb,
	int flags);
struct rt6_info *
rust_helper_ipv6_route_fib6_find_cached_rt(const struct fib6_result *res,
					   const struct in6_addr *daddr,
					   const struct in6_addr *saddr);
void rust_helper_ipv6_route_rt6_copy_init(struct rt6_info *rt,
					  const struct fib6_result *res);
struct rt6_info *
rust_helper_ipv6_route_rt6_cache_alloc(const struct fib6_result *res,
				       const struct in6_addr *daddr,
				       const struct in6_addr *saddr);
void rust_helper_ipv6_route_rt6_uncached_add(struct rt6_info *rt);
struct rt6_info *
rust_helper_ipv6_route_rt6_get_pcpu_route(const struct fib6_result *res);
struct rt6_info *
rust_helper_ipv6_route_rt6_make_pcpu_route(struct net *net,
					   const struct fib6_result *res);
bool rust_helper_ipv6_route_fib6_info_hold_safe(struct fib6_info *f6i);
void rust_helper_ipv6_route_fib6_info_release(struct fib6_info *f6i);
unsigned short
rust_helper_ipv6_route_fib6_info_dst_flags(struct fib6_info *f6i);
struct fib6_nh *rust_helper_ipv6_route_fib6_info_nh(struct fib6_info *f6i);
struct net_device *rust_helper_ipv6_route_fib6_nh_dev(const struct fib6_nh *nh);
int rust_helper_ipv6_route_fib6_nh_gw_family(const struct fib6_nh *nh);
int rust_helper_ipv6_route_fib6_nh_ifindex(const struct fib6_nh *nh);
struct fib6_info *rust_helper_ipv6_route_rt6_from_rcu(struct rt6_info *rt);
void rust_helper_ipv6_route_trace_fib6_table_lookup(
	struct net *net, const struct fib6_result *res,
	struct fib6_table *table, const struct flowi6 *fl6);
bool rust_helper_ipv6_route_rt6_need_strict(const struct in6_addr *daddr);
unsigned int rust_helper_ipv6_route_ipv6_addr_type(const struct in6_addr *addr);
bool rust_helper_ipv6_route_ipv6_addr_any(const struct in6_addr *addr);
struct dst_entry *rust_helper_ipv6_route_l3mdev_link_scope(struct net *net,
							   struct flowi6 *fl6);
unsigned int rust_helper_ipv6_route_dst6_mtu(const struct dst_entry *dst);
void rust_helper_ipv6_route_dst_confirm_neigh(const struct dst_entry *dst,
					      const struct in6_addr *daddr);
int rust_helper_ipv6_route_sk_bound_dev_if(const struct sock *sk);
unsigned int rust_helper_ipv6_route_sk_srcprefs(const struct sock *sk);
void rust_helper_ipv6_route_sk_pmtu_addresses(const struct sock *sk,
					      struct in6_addr *daddr,
					      struct in6_addr *saddr);
bool rust_helper_ipv6_route_net_fwmark_reflect(const struct net *net);
bool rust_helper_ipv6_route_nexthop_fib6_nh_match(struct fib6_info *f6i,
						  const struct dst_entry *dst,
						  const struct rt6_info *rt,
						  struct fib6_result *res);
void rust_helper_ipv6_route_rt6_do_update_pmtu(struct rt6_info *rt, u32 mtu);
void rust_helper_ipv6_route_rt6_update_exception_stamp(struct rt6_info *rt);
int rust_helper_ipv6_route_rt6_insert_exception(struct rt6_info *nrt,
						const struct fib6_result *res);
const struct ipv6hdr *
rust_helper_ipv6_route_skb_ipv6_header(struct sk_buff *skb);
struct net_device *rust_helper_ipv6_route_skb_dev(const struct sk_buff *skb);
struct net *rust_helper_ipv6_route_skb_dev_net(const struct sk_buff *skb);
u32 rust_helper_ipv6_route_skb_mark(const struct sk_buff *skb);
struct ip_tunnel_info *
rust_helper_ipv6_route_skb_tunnel_info(const struct sk_buff *skb);
unsigned int
rust_helper_ipv6_route_skb_tunnel_mode(const struct ip_tunnel_info *info);
__be64
rust_helper_ipv6_route_skb_tunnel_tun_id(const struct ip_tunnel_info *info);
bool rust_helper_ipv6_route_fib6_rules_early_flow_dissect(
	struct net *net, struct sk_buff *skb, struct flowi6 *fl6,
	struct flow_keys *flkeys);
u32 rust_helper_ipv6_route_rt6_multipath_hash(const struct net *net,
					      const struct flowi6 *fl6,
					      const struct sk_buff *skb,
					      struct flow_keys *flkeys);
void rust_helper_ipv6_route_skb_dst_drop(struct sk_buff *skb);
void rust_helper_ipv6_route_skb_dst_set_noref(struct sk_buff *skb,
					      struct dst_entry *dst);
__be32 rust_helper_ipv6_route_ip6_flowinfo(const struct ipv6hdr *iph);
struct dst_entry *rust_helper_ipv6_route_route_redirect_lookup(
	struct net *net, const struct flowi6 *fl6, const struct sk_buff *skb,
	const struct in6_addr *gateway);
void rust_helper_ipv6_route_rt6_do_redirect(struct dst_entry *dst,
					    struct sock *sk,
					    struct sk_buff *skb);

#ifdef CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST

void rust_ipv6_route_lookup_test_reset(void);
void rust_ipv6_route_lookup_test_scope(bool isolated);
void rust_ipv6_route_lookup_test_capture(bool active);
void rust_ipv6_route_lookup_test_fail_next(u32 entry, u32 stage);
u32 rust_ipv6_route_lookup_test_failure_count(void);
u32 rust_ipv6_route_lookup_test_count(u32 entry, u32 stage);
u32 rust_ipv6_route_lookup_test_trace_count(void);
u32 rust_ipv6_route_lookup_test_trace_at(u32 index);

#endif /* CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_IPV6_ROUTE_LOOKUP_STATE */

#endif /* _LINUX_IPV6_ROUTE_LOOKUP_STATE_RUST_H */
