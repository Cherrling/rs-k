/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for native Rust network receive dispatch.
 */

#ifndef _LINUX_NETWORK_RX_DISPATCH_RUST_H
#define _LINUX_NETWORK_RX_DISPATCH_RUST_H

#include <linux/netdevice.h>
#include <linux/skbuff.h>
#include <linux/types.h>

#define RUST_NETWORK_RX_TEST_FAIL_BACKLOG	1
#define RUST_NETWORK_RX_TEST_FAIL_GENERIC_XDP	2

struct list_head;
struct packet_type;

#ifdef CONFIG_RUST_NETWORK_RX_DISPATCH

int netif_rx_internal(struct sk_buff *skb);
int __netif_rx(struct sk_buff *skb);
int netif_rx(struct sk_buff *skb);
bool netdev_is_rx_handler_busy(struct net_device *dev);
int netdev_rx_handler_register(struct net_device *dev,
			       rx_handler_func_t *rx_handler,
			       void *rx_handler_data);
void netdev_rx_handler_unregister(struct net_device *dev);
int __netif_receive_skb_core(struct sk_buff **pskb, bool pfmemalloc,
			     struct packet_type **ppt_prev);
int netif_receive_skb_core(struct sk_buff *skb);
int __netif_receive_skb(struct sk_buff *skb);
void netif_receive_skb_list_internal(struct list_head *head);
int netif_receive_skb(struct sk_buff *skb);
void netif_receive_skb_list(struct list_head *head);

void rust_helper_rx_timestamp_prequeue(struct sk_buff *skb);
void rust_helper_rx_timestamp_postqueue(struct sk_buff *skb);
void rust_helper_rx_trace_netif_rx(struct sk_buff *skb);
void rust_helper_rx_trace_netif_rx_entry(struct sk_buff *skb);
void rust_helper_rx_trace_netif_rx_exit(int ret);
void rust_helper_rx_trace_receive(struct sk_buff *skb);
void rust_helper_rx_trace_receive_entry(struct sk_buff *skb);
void rust_helper_rx_trace_receive_exit(int ret);
bool rust_helper_rx_trace_list_entry_enabled(void);
void rust_helper_rx_trace_list_entry(struct sk_buff *skb);
void rust_helper_rx_trace_list_exit(int ret);

bool rust_helper_rx_irq_context(void);
void rust_helper_rx_assert_irq_context(void);
void rust_helper_rx_local_bh_disable(void);
void rust_helper_rx_local_bh_enable(void);
void rust_helper_rx_rcu_read_lock(void);
void rust_helper_rx_rcu_read_unlock(void);
void rust_helper_rx_migrate_disable(void);
void rust_helper_rx_migrate_enable(void);
int rust_helper_rx_smp_processor_id(void);

bool rust_helper_rx_rps_needed(void);
int rust_helper_rx_get_rps_cpu(struct net_device *dev, struct sk_buff *skb,
			       void **rflow);
int rust_helper_rx_enqueue_backlog(struct sk_buff *skb, int cpu,
				   void *rflow);
void rust_helper_rx_drop_backlog(struct sk_buff *skb);

void rust_helper_rx_assert_rtnl(void);
bool rust_helper_rx_handler_busy(struct net_device *dev);
bool rust_helper_rx_no_handler(struct net_device *dev);
void rust_helper_rx_set_handler_data(struct net_device *dev, void *data);
void rust_helper_rx_set_handler(struct net_device *dev,
				rx_handler_func_t *handler);
void rust_helper_rx_clear_handler(struct net_device *dev);
void rust_helper_rx_clear_handler_data(struct net_device *dev);
void rust_helper_rx_synchronize_net(void);

struct net_device *rust_helper_rx_skb_dev(const struct sk_buff *skb);
struct net *rust_helper_rx_dev_net(const struct net_device *dev);
struct list_head *rust_helper_rx_net_ptype_all(struct net_device *dev);
struct list_head *rust_helper_rx_net_ptype_specific(struct net_device *dev);
u16 rust_helper_rx_skb_protocol(const struct sk_buff *skb);
void rust_helper_rx_skb_set_iif(struct sk_buff *skb);
void rust_helper_rx_skb_set_otherhost(struct sk_buff *skb);
void rust_helper_rx_skb_reset_network_header(struct sk_buff *skb);
bool rust_helper_rx_transport_header_was_set(const struct sk_buff *skb);
void rust_helper_rx_skb_reset_transport_header(struct sk_buff *skb);
void rust_helper_rx_skb_reset_mac_len(struct sk_buff *skb);
void rust_helper_rx_skb_reset_redirect(struct sk_buff *skb);
void rust_helper_rx_processed_inc(void);

bool rust_helper_rx_generic_xdp_needed(void);
int rust_helper_rx_generic_xdp(struct net_device *dev,
			       struct sk_buff **pskb);
bool rust_helper_rx_eth_type_vlan(u16 protocol);
struct sk_buff *rust_helper_rx_skb_vlan_untag(struct sk_buff *skb);
bool rust_helper_rx_skip_tc_classify(struct sk_buff *skb);
bool rust_helper_rx_ingress_needed(void);
void rust_helper_rx_nf_skip_egress(struct sk_buff *skb, bool skip);
struct sk_buff *rust_helper_rx_tc_ingress(struct sk_buff *skb,
					  struct packet_type **pt_prev,
					  int *ret,
					  struct net_device *orig_dev,
					  bool *another);
bool rust_helper_rx_nf_ingress_active(struct sk_buff *skb);
int rust_helper_rx_nf_ingress(struct sk_buff *skb);
bool rust_helper_rx_vlan_tag_present(const struct sk_buff *skb);
unsigned int rust_helper_rx_vlan_tag_id(const struct sk_buff *skb);
void rust_helper_rx_vlan_clear_tag(struct sk_buff *skb);
bool rust_helper_rx_vlan_do_receive(struct sk_buff **skb);
bool rust_helper_rx_netdev_uses_dsa(const struct net_device *dev);

struct packet_type *rust_helper_rx_ptype_next(struct list_head *head,
					      struct packet_type *ptype);
struct list_head *rust_helper_rx_ptype_hash(u16 protocol);
int rust_helper_rx_deliver_skb(struct sk_buff *skb,
			       struct packet_type *pt,
			       struct net_device *orig_dev);
int rust_helper_rx_dispatch_protocol(struct sk_buff *skb,
				     struct packet_type *pt,
				     struct net_device *orig_dev);

int rust_helper_rx_call_handler(struct net_device *dev,
				struct sk_buff **pskb);
void rust_helper_rx_bug(void) __noreturn;
void rust_helper_rx_drop_counter(struct net_device *dev);
void rust_helper_rx_nohandler_counter(struct net_device *dev);
void rust_helper_rx_free_skb(struct sk_buff *skb, unsigned int reason);

bool rust_helper_rx_sk_memalloc_socks(void);
bool rust_helper_rx_skb_pfmemalloc(const struct sk_buff *skb);
unsigned int rust_helper_rx_memalloc_noreclaim_save(void);
void rust_helper_rx_memalloc_noreclaim_restore(unsigned int flags);

void rust_helper_rx_list_init(struct list_head *head);
bool rust_helper_rx_list_empty(const struct list_head *head);
struct sk_buff *rust_helper_rx_list_first(struct list_head *head);
struct sk_buff *rust_helper_rx_list_next(struct list_head *head,
					 struct sk_buff *skb);
void rust_helper_rx_list_cut_before(struct list_head *list,
				    struct list_head *head,
				    struct sk_buff *skb);
void rust_helper_rx_list_splice_init(struct list_head *list,
				     struct list_head *head);
void rust_helper_rx_skb_list_del_init(struct sk_buff *skb);
void rust_helper_rx_list_add_tail(struct list_head *head,
				  struct sk_buff *skb);
bool rust_helper_rx_skb_defer_timestamp(struct sk_buff *skb);
bool rust_helper_rx_dispatch_list_protocol(struct list_head *head,
					   struct packet_type *pt,
					   struct net_device *orig_dev);

#ifdef CONFIG_NETWORK_RX_DISPATCH_KUNIT_TEST

bool rust_helper_rx_test_failure(unsigned int stage);
void rust_helper_rx_test_generic_xdp_drop(struct sk_buff *skb);
void rust_network_rx_test_fail_next(unsigned int stage);
void rust_network_rx_test_reset(void);
unsigned int rust_network_rx_test_failure_count(void);

#endif

#endif /* CONFIG_RUST_NETWORK_RX_DISPATCH */

#endif /* _LINUX_NETWORK_RX_DISPATCH_RUST_H */
