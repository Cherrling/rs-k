/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_IPV4_ROUTE_LOOKUP_STATE_RUST_H
#define _LINUX_IPV4_ROUTE_LOOKUP_STATE_RUST_H

#include <linux/types.h>

struct dst_entry;
struct fib_info;
struct fib_nh_common;
struct fib_nh_exception;
struct fib_result;
struct flowi;
struct flowi4;
struct in_device;
struct net;
struct net_device;
struct rtable;
struct sk_buff;
struct sock;

#define RUST_IPV4_ROUTE_ADDR_MULTICAST 0x0001
#define RUST_IPV4_ROUTE_ADDR_LBCAST 0x0002
#define RUST_IPV4_ROUTE_ADDR_LOOPBACK 0x0004
#define RUST_IPV4_ROUTE_ADDR_ZERONET 0x0008
#define RUST_IPV4_ROUTE_ADDR_LOCAL_MULTICAST 0x0010

#define RUST_IPV4_ROUTE_DEV_LOOPBACK 0x0001
#define RUST_IPV4_ROUTE_DEV_UP 0x0002
#define RUST_IPV4_ROUTE_DEV_L3_MASTER 0x0004

#define RUST_IPV4_ROUTE_INDEV_ROUTE_LOCALNET 0x0001
#define RUST_IPV4_ROUTE_INDEV_NOXFRM 0x0002
#define RUST_IPV4_ROUTE_INDEV_MFORWARD 0x0004

#define RUST_IPV4_ROUTE_STAT_OUT_SLOW_TOT 1
#define RUST_IPV4_ROUTE_STAT_OUT_SLOW_MC 2

#define RUST_IPV4_ROUTE_TEST_STAGE_ENTRY 0
#define RUST_IPV4_ROUTE_TEST_STAGE_PROGRESS 1
#define RUST_IPV4_ROUTE_TEST_STAGE_ROLLBACK 2
#define RUST_IPV4_ROUTE_TEST_STAGE_COMPLETE 3
#define RUST_IPV4_ROUTE_TEST_STAGE_COUNT 4

#define RUST_IPV4_ROUTE_TEST_ENTRY_ALLOC 1
#define RUST_IPV4_ROUTE_TEST_ENTRY_MKROUTE 2
#define RUST_IPV4_ROUTE_TEST_ENTRY_HASH_RCU 3
#define RUST_IPV4_ROUTE_TEST_ENTRY_HASH 4
#define RUST_IPV4_ROUTE_TEST_ENTRY_FLOW 5
#define RUST_IPV4_ROUTE_TEST_ENTRY_UPDATE_PMTU 6
#define RUST_IPV4_ROUTE_TEST_ENTRY_PMTU 7
#define RUST_IPV4_ROUTE_TEST_ENTRY_REDIRECT 8
#define RUST_IPV4_ROUTE_TEST_ENTRY_COUNT 8

#define RUST_IPV4_ROUTE_TEST_TRACE_RCU_LOCK 1
#define RUST_IPV4_ROUTE_TEST_TRACE_RCU_UNLOCK 2
#define RUST_IPV4_ROUTE_TEST_TRACE_ALLOC 3
#define RUST_IPV4_ROUTE_TEST_TRACE_ALLOC_DONE 4
#define RUST_IPV4_ROUTE_TEST_TRACE_ROUTE_CHECK 5
#define RUST_IPV4_ROUTE_TEST_TRACE_ROUTE_CACHE 6
#define RUST_IPV4_ROUTE_TEST_TRACE_ROUTE_SUCCESS 7
#define RUST_IPV4_ROUTE_TEST_TRACE_LOOKUP 8
#define RUST_IPV4_ROUTE_TEST_TRACE_FIB 9
#define RUST_IPV4_ROUTE_TEST_TRACE_FLOW_OIF 10
#define RUST_IPV4_ROUTE_TEST_TRACE_XFRM 11
#define RUST_IPV4_ROUTE_TEST_TRACE_RELEASE 12
#define RUST_IPV4_ROUTE_TEST_TRACE_PMTU 13
#define RUST_IPV4_ROUTE_TEST_TRACE_PMTU_WRITE 14
#define RUST_IPV4_ROUTE_TEST_TRACE_REDIRECT 15
#define RUST_IPV4_ROUTE_TEST_TRACE_REDIRECT_WRITE 16
#define RUST_IPV4_ROUTE_TEST_TRACE_SELECT 17

#ifdef CONFIG_RUST_IPV4_ROUTE_LOOKUP_STATE

/*
 * These formerly static route helpers become direct Rust definitions.
 * Fallback builds keep their original C definitions.
 */
struct rtable *__mkroute_output(const struct fib_result *res,
				const struct flowi4 *fl4, int orig_oif,
				struct net_device *dev_out, unsigned int flags);
void __ip_rt_update_pmtu(struct rtable *rt, struct flowi4 *fl4, u32 mtu);

void rust_helper_ipv4_route_rcu_read_lock(void);
void rust_helper_ipv4_route_rcu_read_unlock(void);
struct rtable *rust_helper_ipv4_route_error(int error);
bool rust_helper_ipv4_route_is_error(const void *ptr);
void rust_helper_ipv4_route_put(struct rtable *rt);
bool rust_helper_ipv4_route_dst_hold_safe(struct dst_entry *dst);
unsigned long rust_helper_ipv4_route_jiffies(void);
bool rust_helper_ipv4_route_time_before(unsigned long first,
					unsigned long second);
int rust_helper_ipv4_route_rt_genid(struct net_device *dev);
int rust_helper_ipv4_route_current_genid(const struct rtable *rt);
void *rust_helper_ipv4_route_dst_alloc(struct net_device *dev, bool noxfrm);
void rust_helper_ipv4_route_rt_clear_pmtu(struct rtable *rt);
void rust_helper_ipv4_route_set_default_output(struct rtable *rt);
void rust_helper_ipv4_route_set_local_input(struct rtable *rt);
void rust_helper_ipv4_route_set_multicast_output(struct rtable *rt);
void rust_helper_ipv4_route_set_mroute_callbacks(struct rtable *rt);
unsigned int rust_helper_ipv4_route_addr_class(__be32 addr);
unsigned int rust_helper_ipv4_route_dev_class(struct net_device *dev);
struct in_device *rust_helper_ipv4_route_in_dev_get_rcu(struct net_device *dev);
unsigned int rust_helper_ipv4_route_in_dev_class(struct in_device *in_dev);
bool rust_helper_ipv4_route_ip_check_mc_rcu(struct in_device *in_dev,
					    __be32 daddr, __be32 saddr,
					    u8 protocol);
struct net_device *
rust_helper_ipv4_route_l3mdev_master_dev_rcu(struct net_device *dev);
struct net_device *rust_helper_ipv4_route_loopback_dev(struct net *net);
struct net_device *rust_helper_ipv4_route_dev_by_index_rcu(struct net *net,
							   int ifindex);
struct net_device *rust_helper_ipv4_route_ip_dev_find(struct net *net,
						      __be32 addr);
__be32 rust_helper_ipv4_route_inet_select_addr(struct net_device *dev,
					       __be32 dst, u8 scope);
int rust_helper_ipv4_route_fib_lookup(struct net *net, struct flowi4 *fl4,
				      struct fib_result *res);
void rust_helper_ipv4_route_fib_select_path(struct net *net,
					    struct fib_result *res,
					    struct flowi4 *fl4,
					    const struct sk_buff *skb);
struct net_device *
rust_helper_ipv4_route_fib_result_dev(const struct fib_result *res);
int rust_helper_ipv4_route_fib_result_oif(const struct fib_result *res);
struct fib_nh_common *
rust_helper_ipv4_route_fib_result_nhc(const struct fib_result *res);
__be32 rust_helper_ipv4_route_fib_result_prefsrc(const struct fib_result *res);
unsigned int
rust_helper_ipv4_route_fib_info_num_path(const struct fib_info *fi);
struct fib_nh_common *
rust_helper_ipv4_route_fib_info_nhc(const struct fib_info *fi,
				    unsigned int index);
bool rust_helper_ipv4_route_nhc_gateway_link(const struct fib_nh_common *nhc);
struct fib_nh_exception *
rust_helper_ipv4_route_find_exception(struct fib_nh_common *nhc, __be32 daddr);
struct rtable *
rust_helper_ipv4_route_exception_output_rt(struct fib_nh_exception *fnhe);
struct rtable *
rust_helper_ipv4_route_nhc_pcpu_output_rt(struct fib_nh_common *nhc);
short rust_helper_ipv4_route_dst_obsolete_read(const struct rtable *rt);
void rust_helper_ipv4_route_rt_set_nexthop(struct rtable *rt, __be32 daddr,
					   const struct fib_result *res,
					   struct fib_nh_exception *fnhe,
					   struct fib_info *fi, u16 type,
					   u32 itag, bool do_cache);
void rust_helper_ipv4_route_lwtunnel_set_redirect(struct rtable *rt);
void rust_helper_ipv4_route_stat_increment(unsigned int stat);
u32 rust_helper_ipv4_route_net_min_pmtu(const struct net *net);
u32 rust_helper_ipv4_route_net_mtu_expires(const struct net *net);
struct net *rust_helper_ipv4_route_dst_dev_net_rcu(const struct dst_entry *dst);
bool rust_helper_ipv4_route_ip_mtu_locked(const struct dst_entry *dst);
u32 rust_helper_ipv4_route_ipv4_mtu(const struct dst_entry *dst);
u32 rust_helper_ipv4_route_rt_pmtu(const struct rtable *rt);
unsigned long
rust_helper_ipv4_route_dst_expires_read(const struct dst_entry *dst);
void rust_helper_ipv4_route_update_or_create_fnhe(struct fib_nh_common *nhc,
						  __be32 daddr, __be32 gw,
						  u32 pmtu, bool lock,
						  unsigned long expires);
void rust_helper_ipv4_route_build_pmtu_flow(struct net *net, struct flowi4 *fl4,
					    const struct sk_buff *skb, int oif,
					    u8 protocol);
void rust_helper_ipv4_route_build_redirect_flow(struct net *net,
						struct flowi4 *fl4,
						const struct sk_buff *skb,
						int oif, u8 protocol);
void rust_helper_ipv4_route_do_redirect(struct rtable *rt, struct sk_buff *skb,
					struct flowi4 *fl4);
struct dst_entry *
rust_helper_ipv4_route_xfrm_lookup_route(struct net *net, struct dst_entry *dst,
					 struct flowi4 *fl4,
					 const struct sock *sk);
struct rtable *rust_helper_ipv4_route_dst_to_rtable(struct dst_entry *dst);

#ifdef CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST

void rust_ipv4_route_lookup_test_reset(void);
void rust_ipv4_route_lookup_test_scope(bool isolated);
void rust_ipv4_route_lookup_test_capture(bool active);
void rust_ipv4_route_lookup_test_fail_next(u32 entry, u32 stage);
u32 rust_ipv4_route_lookup_test_failure_count(void);
u32 rust_ipv4_route_lookup_test_count(u32 entry, u32 stage);
u32 rust_ipv4_route_lookup_test_trace_count(void);
u32 rust_ipv4_route_lookup_test_trace_at(u32 index);

#endif /* CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_IPV4_ROUTE_LOOKUP_STATE */

#endif /* _LINUX_IPV4_ROUTE_LOOKUP_STATE_RUST_H */
