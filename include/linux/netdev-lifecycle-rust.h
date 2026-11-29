/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for the native Rust network-device lifecycle.
 */

#ifndef _LINUX_NETDEV_LIFECYCLE_RUST_H
#define _LINUX_NETDEV_LIFECYCLE_RUST_H

#include <linux/list.h>
#include <linux/netdev_features.h>
#include <linux/netdevice.h>
#include <linux/netlink.h>
#include <linux/types.h>

struct nlmsghdr;

#define RUST_NETDEV_MAX_NAME			IFNAMSIZ
#define RUST_NETDEV_MAX_QUEUES			0xffffU
#define RUST_NETDEV_INIT_GROUP			INIT_NETDEV_GROUP
#define RUST_NETDEV_DEFAULT_TX_QUEUE_LEN	DEFAULT_TX_QUEUE_LEN
#define RUST_NETDEV_IFF_NO_QUEUE		IFF_NO_QUEUE
#define RUST_NETDEV_IFF_LOOPBACK		IFF_LOOPBACK

#define RUST_NETDEV_PRIV_FLAGS_DEFAULT \
	(IFF_XMIT_DST_RELEASE | IFF_XMIT_DST_RELEASE_PERM)

#define RUST_NETDEV_GSO_LEGACY_MAX_SIZE		GSO_LEGACY_MAX_SIZE
#define RUST_NETDEV_GSO_MAX_SEGS		GSO_MAX_SEGS
#define RUST_NETDEV_GRO_LEGACY_MAX_SIZE		GRO_LEGACY_MAX_SIZE
#define RUST_NETDEV_TSO_LEGACY_MAX_SIZE		TSO_LEGACY_MAX_SIZE
#define RUST_NETDEV_TSO_MAX_SEGS		TSO_MAX_SEGS

#define RUST_NETDEV_F_SOFT_FEATURES \
	(NETIF_F_SOFT_FEATURES)
#define RUST_NETDEV_F_SOFT_FEATURES_OFF \
	(NETIF_F_SOFT_FEATURES_OFF)
#define RUST_NETDEV_F_HW_VLAN_CTAG_FILTER \
	(NETIF_F_HW_VLAN_CTAG_FILTER)
#define RUST_NETDEV_F_RX_UDP_TUNNEL_PORT \
	(NETIF_F_RX_UDP_TUNNEL_PORT)
#define RUST_NETDEV_F_NOCACHE_COPY \
	(NETIF_F_NOCACHE_COPY)
#define RUST_NETDEV_F_TSO \
	(NETIF_F_TSO)
#define RUST_NETDEV_F_TSO_MANGLEID \
	(NETIF_F_TSO_MANGLEID)
#define RUST_NETDEV_F_HIGHDMA \
	(NETIF_F_HIGHDMA)
#define RUST_NETDEV_F_SG \
	(NETIF_F_SG)
#define RUST_NETDEV_F_GSO_PARTIAL \
	(NETIF_F_GSO_PARTIAL)

#define RUST_NETREG_UNINITIALIZED		NETREG_UNINITIALIZED
#define RUST_NETREG_REGISTERED			NETREG_REGISTERED
#define RUST_NETREG_UNREGISTERING		NETREG_UNREGISTERING
#define RUST_NETREG_UNREGISTERED		NETREG_UNREGISTERED
#define RUST_NETREG_DUMMY			NETREG_DUMMY
#define RUST_NETREG_RELEASED			NETREG_RELEASED

#define RUST_NET_ADDR_PERM			NET_ADDR_PERM

#define RUST_NETDEV_TEST_FAIL_ALLOC		1
#define RUST_NETDEV_TEST_FAIL_REFS		2
#define RUST_NETDEV_TEST_FAIL_ADDRS		3
#define RUST_NETDEV_TEST_FAIL_TXQ		4
#define RUST_NETDEV_TEST_FAIL_RXQ		5
#define RUST_NETDEV_TEST_FAIL_ETHTOOL		6
#define RUST_NETDEV_TEST_FAIL_CFG		7
#define RUST_NETDEV_TEST_FAIL_NAPI		8
#define RUST_NETDEV_TEST_FAIL_NAME_NODE		9
#define RUST_NETDEV_TEST_FAIL_PCPU_STATS	10
#define RUST_NETDEV_TEST_FAIL_INDEX		11
#define RUST_NETDEV_TEST_FAIL_POST_INIT		12

#ifdef CONFIG_RUST_NETDEV_LIFECYCLE

void unregister_netdevice_many_notify(struct list_head *head, u32 portid,
				      const struct nlmsghdr *nlh);

struct net_device *rust_helper_netdev_alloc_mem(int sizeof_priv);
void rust_helper_netdev_assert_name(const char *name);
void rust_helper_netdev_warn_zero_txq(void);
void rust_helper_netdev_warn_zero_rxq(void);
int rust_helper_netdev_ref_init(struct net_device *dev);
void rust_helper_netdev_ref_exit_raw(struct net_device *dev);
int rust_helper_netdev_addr_init(struct net_device *dev);
void rust_helper_netdev_init_layout(struct net_device *dev);
unsigned int rust_helper_netdev_tx_queue_len(const struct net_device *dev);
void rust_helper_netdev_disable_queue(struct net_device *dev);
void rust_helper_netdev_set_queue_counts(struct net_device *dev,
					 unsigned int txqs,
					 unsigned int rxqs);
int rust_helper_netdev_alloc_tx_queues(struct net_device *dev);
int rust_helper_netdev_alloc_rx_queues(struct net_device *dev);
int rust_helper_netdev_alloc_ethtool(struct net_device *dev);
int rust_helper_netdev_alloc_cfg(struct net_device *dev);
int rust_helper_netdev_alloc_napi_config(struct net_device *dev,
					 unsigned int maxqs);
void rust_helper_netdev_finish_alloc(struct net_device *dev,
				     const char *name,
				     unsigned char name_assign_type);
void rust_helper_netdev_init_dummy(struct net_device *dev);

unsigned int rust_helper_netdev_reg_state(const struct net_device *dev);
void rust_helper_netdev_assert_rtnl(void);
void rust_helper_netdev_defer_free(struct net_device *dev);
void rust_helper_netdev_warn_cfg_mismatch(const struct net_device *dev);
void rust_helper_netdev_free_config(struct net_device *dev);
void rust_helper_netdev_free_tx_queues(struct net_device *dev);
void rust_helper_netdev_free_rx_queues(struct net_device *dev);
void rust_helper_netdev_free_ingress(struct net_device *dev);
void rust_helper_netdev_flush_addrs(struct net_device *dev);
void rust_helper_netdev_napi_exit(struct net_device *dev);
void rust_helper_netdev_del_cpu_rmap(struct net_device *dev);
void rust_helper_netdev_ref_tracker_exit(struct net_device *dev);
void rust_helper_netdev_free_pcpu_refcnt(struct net_device *dev);
void rust_helper_netdev_free_core_stats(struct net_device *dev);
void rust_helper_netdev_free_xdp_bulkq(struct net_device *dev);
void rust_helper_netdev_free_phy_topology(struct net_device *dev);
void rust_helper_netdev_destroy_lock(struct net_device *dev);
void rust_helper_netdev_raw_free(struct net_device *dev);
void rust_helper_netdev_mark_released(struct net_device *dev);
void rust_helper_netdev_put_device(struct net_device *dev);
void rust_helper_netdev_assert_released_state(const struct net_device *dev);

void rust_helper_netdev_check_registration(struct net_device *dev);
void rust_helper_netdev_might_sleep(void);
int rust_helper_netdev_ethtool_check(const struct net_device *dev);
void rust_helper_netdev_init_ethtool_addr(struct net_device *dev);
struct net *rust_helper_netdev_net(const struct net_device *dev);
int rust_helper_netdev_valid_name(struct net *net, struct net_device *dev);
int rust_helper_netdev_alloc_name_node(struct net_device *dev);
int rust_helper_netdev_ndo_init(struct net_device *dev);
bool rust_helper_netdev_vlan_accel_invalid(const struct net_device *dev);
bool rust_helper_netdev_ops_lock_async_missing(const struct net_device *dev);
int rust_helper_netdev_alloc_pcpu_stats(struct net_device *dev);
int rust_helper_netdev_reserve_ifindex(struct net *net, int requested);
int rust_helper_netdev_post_init_notifier(struct net_device *dev);
int rust_helper_netdev_register_kobject(struct net_device *dev);
void rust_helper_netdev_set_reg_state(struct net_device *dev,
				      unsigned int state);
void rust_helper_netdev_update_features(struct net_device *dev);
void rust_helper_netdev_mark_present(struct net_device *dev);
void rust_helper_netdev_linkwatch_init(struct net_device *dev);
void rust_helper_netdev_init_scheduler(struct net_device *dev);
void rust_helper_netdev_registered_hold(struct net_device *dev);
void rust_helper_netdev_list_device(struct net_device *dev);
void rust_helper_netdev_add_randomness(const struct net_device *dev);
void rust_helper_netdev_copy_perm_addr(struct net_device *dev);
int rust_helper_netdev_register_notifier(struct net_device *dev);
void rust_helper_netdev_uevent_add(struct net_device *dev);
void rust_helper_netdev_rtmsg_newlink(struct net_device *dev);
void rust_helper_netdev_notify_pre_uninit(struct net_device *dev);
void rust_helper_netdev_release_ifindex(struct net_device *dev);
void rust_helper_netdev_free_pcpu_stats(struct net_device *dev);
void rust_helper_netdev_ndo_uninit(struct net_device *dev);
void rust_helper_netdev_priv_destructor(struct net_device *dev);
void rust_helper_netdev_free_name_node(struct net_device *dev);
void rust_helper_netdev_disable_auto_free(struct net_device *dev);

void rust_helper_netdev_check_unregister(void);
void rust_helper_netdev_check_unreg_queue(const struct net_device *dev);
bool rust_helper_netdev_list_empty(const struct list_head *head);
struct net_device *rust_helper_netdev_unreg_first(struct list_head *head);
struct net_device *
rust_helper_netdev_unreg_next(struct net_device *dev, struct list_head *head);
void rust_helper_netdev_never_registered(const struct net_device *dev);
void rust_helper_netdev_delete_unreg(struct net_device *dev);
void rust_helper_netdev_mark_dismantle(struct net_device *dev);
bool rust_helper_netdev_is_up(const struct net_device *dev);
bool rust_helper_netdev_needs_ops_lock(const struct net_device *dev);
void rust_helper_netdev_close_prepare(struct net_device *dev,
				      struct list_head *close_head);
void rust_helper_netdev_close_ops_cond(struct list_head *close_head);
void rust_helper_netdev_close_ops_final(struct list_head *close_head);
void rust_helper_netdev_close_prepare_other(struct net_device *dev,
					    struct list_head *close_head);
void rust_helper_netdev_close_unlink(struct list_head *close_head);
void rust_helper_netdev_unlist(struct net_device *dev);
void rust_helper_netdev_flush_all_backlogs(void);
void rust_helper_netdev_synchronize_net(void);
void rust_helper_netdev_lock_ops(struct net_device *dev);
void rust_helper_netdev_shutdown(struct net_device *dev);
void rust_helper_netdev_tcx_uninstall(struct net_device *dev);
void rust_helper_netdev_xdp_uninstall(struct net_device *dev);
void rust_helper_netdev_memory_provider_uninstall(struct net_device *dev);
void rust_helper_netdev_cancel_work(struct net_device *dev);
void rust_helper_netdev_unlock_ops(struct net_device *dev);
void rust_helper_netdev_bpf_unregister(struct net_device *dev);
void rust_helper_netdev_disable_xstats(struct net_device *dev);
void rust_helper_netdev_notify_unregister(struct net_device *dev);
struct sk_buff *
rust_helper_netdev_build_dellink(struct net_device *dev, u32 portid,
				 const struct nlmsghdr *nlh);
void rust_helper_netdev_flush_uc_mc(struct net_device *dev);
void rust_helper_netdev_free_rss(struct net_device *dev);
void rust_helper_netdev_destroy_rss_lock(struct net_device *dev);
void rust_helper_netdev_shaper_flush(struct net_device *dev);
void rust_helper_netdev_send_dellink(struct sk_buff *skb,
				     struct net_device *dev, u32 portid,
				     const struct nlmsghdr *nlh);
void rust_helper_netdev_warn_links(struct net_device *dev);
void rust_helper_netdev_unregister_kobject(struct net_device *dev);
void rust_helper_netdev_reset_xps(struct net_device *dev);
void rust_helper_netdev_debug_remove_unreg_net(struct net_device *dev);
void rust_helper_netdev_drop_registered_tracker(struct net_device *dev);
void rust_helper_netdev_set_todo(struct net_device *dev);
void rust_helper_netdev_add_unreg_count(unsigned int count);
void rust_helper_netdev_list_del(struct list_head *head);
void rust_helper_netdev_list_init(struct list_head *head);
void rust_helper_netdev_list_add(struct net_device *dev,
				 struct list_head *head);
void rust_helper_netdev_queue_move(struct net_device *dev,
				   struct list_head *head);
bool rust_helper_netdev_rtnl_net_lock_killable(struct net *net);
void rust_helper_netdev_rtnl_net_unlock(struct net *net);
void rust_helper_netdev_rtnl_net_dev_lock(struct net_device *dev);
void rust_helper_netdev_rtnl_net_dev_unlock(struct net_device *dev);

#ifdef CONFIG_NETDEV_LIFECYCLE_KUNIT_TEST

bool rust_helper_netdev_test_failure(unsigned int stage);
void rust_netdev_test_fail_next(unsigned int stage);
void rust_netdev_test_reset(void);
unsigned int rust_netdev_test_failure_count(void);

#endif

#endif /* CONFIG_RUST_NETDEV_LIFECYCLE */

#endif /* _LINUX_NETDEV_LIFECYCLE_RUST_H */
