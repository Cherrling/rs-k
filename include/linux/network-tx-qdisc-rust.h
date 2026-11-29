/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for native Rust transmit queue and qdisc policy.
 */

#ifndef _LINUX_NETWORK_TX_QDISC_RUST_H
#define _LINUX_NETWORK_TX_QDISC_RUST_H

#include <linux/spinlock_types.h>
#include <linux/types.h>

struct Qdisc;
struct Qdisc_ops;
struct net_device;
struct netdev_queue;
struct netlink_ext_ack;
struct sk_buff;
struct sk_buff_head;
struct sock;

#define RUST_TX_QDISC_TEST_FAIL_ALLOC		1
#define RUST_TX_QDISC_TEST_FAIL_CPU_BSTATS	2
#define RUST_TX_QDISC_TEST_FAIL_CPU_QSTATS	3
#define RUST_TX_QDISC_TEST_FAIL_INIT		4
#define RUST_TX_QDISC_TEST_FAIL_XMIT_BUSY	5

#define RUST_TX_QDISC_DEFER_FIRST		1
#define RUST_TX_QDISC_DEFER_PENDING		0
#define RUST_TX_QDISC_DEFER_DROP		(-1)

#ifdef CONFIG_RUST_NETWORK_TX_QDISC

u16 dev_pick_tx_zero(struct net_device *dev, struct sk_buff *skb,
		     struct net_device *sb_dev);
int sk_tx_queue_get(const struct sock *sk);
u16 netdev_pick_tx(struct net_device *dev, struct sk_buff *skb,
		   struct net_device *sb_dev);
struct netdev_queue *netdev_core_pick_tx(struct net_device *dev,
					 struct sk_buff *skb,
					 struct net_device *sb_dev);
int __dev_queue_xmit(struct sk_buff *skb, struct net_device *sb_dev);
int __dev_direct_xmit(struct sk_buff *skb, u16 queue_id);
struct sk_buff *validate_xmit_skb_list(struct sk_buff *skb,
				       struct net_device *dev, bool *again);
int __dev_xmit_skb(struct sk_buff *skb, struct Qdisc *q,
		   struct net_device *dev, struct netdev_queue *txq);
bool sch_direct_xmit(struct sk_buff *skb, struct Qdisc *q,
		     struct net_device *dev, struct netdev_queue *txq,
		     spinlock_t *root_lock, bool validate);
struct sk_buff *dequeue_skb(struct Qdisc *q, bool *validate,
			    int *packets, int budget);
bool qdisc_restart(struct Qdisc *q, int *packets, int budget);
void __qdisc_run(struct Qdisc *q);
struct Qdisc *qdisc_alloc(struct netdev_queue *dev_queue,
			  const struct Qdisc_ops *ops,
			  struct netlink_ext_ack *extack);
struct Qdisc *qdisc_create_dflt(struct netdev_queue *dev_queue,
				const struct Qdisc_ops *ops,
				unsigned int parentid,
				struct netlink_ext_ack *extack);
void qdisc_reset(struct Qdisc *qdisc);

void rust_helper_tx_prepare_queue_xmit(struct sk_buff *skb);
int rust_helper_tx_pkt_len_segs_init(struct sk_buff *skb);
u32 rust_helper_tx_skb_priority(const struct sk_buff *skb);
void *rust_helper_tx_read_priomap(struct net_device *dev);
struct sock *rust_helper_tx_full_sk(struct sk_buff *skb);
u32 rust_helper_tx_sock_prioidx(const struct sock *sk);
u32 rust_helper_tx_priomap_len(const void *map);
u32 rust_helper_tx_priomap_read(const void *map, u32 index);
void rust_helper_tx_set_skb_priority(struct sk_buff *skb, u32 priority);
void rust_helper_tx_mark_egress(struct sk_buff *skb);
void rust_helper_tx_drop_counter(struct net_device *dev);
void rust_helper_tx_free_skb(struct sk_buff *skb);
void rust_helper_tx_free_skb_reason(struct sk_buff *skb, unsigned int reason);
void rust_helper_tx_free_skb_list(struct sk_buff *skb);

bool rust_helper_tx_egress_needed(void);
bool rust_helper_tx_nf_egress_active(void);
struct sk_buff *rust_helper_tx_nf_egress(struct sk_buff *skb, int *ret,
					 struct net_device *dev);
bool rust_helper_tx_skip_txqueue(bool skip);
void rust_helper_tx_nf_skip_egress(struct sk_buff *skb, bool skip);
struct sk_buff *rust_helper_tx_sch_egress(struct sk_buff *skb, int *ret,
					  struct net_device *dev);
struct netdev_queue *rust_helper_tx_queue_mapping(struct net_device *dev,
						  struct sk_buff *skb);

bool rust_helper_tx_xmit_dst_release(struct net_device *dev);
void rust_helper_tx_skb_dst_drop(struct sk_buff *skb);
void rust_helper_tx_skb_dst_force(struct sk_buff *skb);
struct Qdisc *rust_helper_tx_read_qdisc(struct netdev_queue *txq);
void rust_helper_tx_trace_queue(struct sk_buff *skb);

struct sock *rust_helper_tx_skb_socket(struct sk_buff *skb);
struct net_device *rust_helper_tx_skb_dev(const struct sk_buff *skb);
bool rust_helper_tx_skb_ooo_okay(struct sk_buff *skb);
bool rust_helper_tx_sk_fullsock(const struct sock *sk);
bool rust_helper_tx_sk_has_dst(const struct sock *sk);
u16 rust_helper_tx_sk_queue_mapping(const struct sock *sk);
int rust_helper_tx_sk_reselection(const struct sock *sk);
bool rust_helper_tx_sk_mapping_expired(const struct sock *sk, int reselection);
void rust_helper_tx_sk_queue_set(struct sock *sk, int queue);
int rust_helper_tx_get_xps_queue(struct net_device *dev,
				 struct net_device *sb_dev,
				 struct sk_buff *skb);
u16 rust_helper_tx_skb_hash(const struct net_device *dev,
			    const struct net_device *sb_dev,
			    struct sk_buff *skb);
void rust_helper_tx_sanitize_sender_cpu(struct sk_buff *skb);
u16 rust_helper_tx_cap_queue(struct net_device *dev, u16 queue);
void rust_helper_tx_set_queue_mapping(struct sk_buff *skb, u16 queue);
u16 rust_helper_tx_get_queue_mapping(const struct sk_buff *skb);
struct netdev_queue *rust_helper_tx_get_queue(struct net_device *dev,
					      unsigned int queue);
struct netdev_queue *rust_helper_tx_skb_queue(const struct net_device *dev,
					      const struct sk_buff *skb);

struct sk_buff *rust_helper_tx_validate_skb(struct sk_buff *skb,
					    struct net_device *dev,
					    bool *again);
bool rust_helper_tx_ptr_is_err(const void *ptr);
long rust_helper_tx_ptr_err(const void *ptr);
struct sk_buff *rust_helper_tx_skb_detach(struct sk_buff *skb);
void rust_helper_tx_skb_set_prev_self(struct sk_buff *skb);
struct sk_buff *rust_helper_tx_skb_prev(struct sk_buff *skb);
struct sk_buff *rust_helper_tx_skb_next(const struct sk_buff *skb);
void rust_helper_tx_skb_set_next(struct sk_buff *skb, struct sk_buff *next);

bool rust_helper_tx_device_up(const struct net_device *dev);
bool rust_helper_tx_device_running(const struct net_device *dev);
bool rust_helper_tx_device_carrier_ok(const struct net_device *dev);
int rust_helper_tx_cpu(void);
bool rust_helper_tx_queue_owned(struct netdev_queue *txq, unsigned int cpu);
bool rust_helper_tx_recursion_limit(void);
void rust_helper_tx_recursion_inc(void);
void rust_helper_tx_recursion_dec(void);
void rust_helper_tx_hard_lock(struct net_device *dev,
			      struct netdev_queue *txq, unsigned int cpu);
void rust_helper_tx_hard_unlock(struct net_device *dev,
				struct netdev_queue *txq);
bool rust_helper_tx_queue_stopped(const struct netdev_queue *txq);
bool rust_helper_tx_queue_frozen_or_stopped(const struct netdev_queue *txq);
bool rust_helper_tx_queue_frozen_or_drv_stopped(const struct netdev_queue *txq);
struct sk_buff *rust_helper_tx_hard_start_xmit(struct sk_buff *skb,
					       struct net_device *dev,
					       struct netdev_queue *txq,
					       int *ret);
bool rust_helper_tx_xmit_complete(int ret);
void rust_helper_tx_warn_virtual_queue(const struct net_device *dev);
void rust_helper_tx_warn_recursion(const struct net_device *dev);
void rust_helper_tx_warn_bad_xmit(const struct net_device *dev,
				  const struct Qdisc *q, int ret);
struct netdev_queue *rust_helper_tx_skb_tx_queue(struct net_device *dev,
						 struct sk_buff *skb);
int rust_helper_tx_start_xmit(struct sk_buff *skb, struct net_device *dev,
			      struct netdev_queue *txq);

void rust_helper_tx_qdisc_calculate_pkt_len(struct sk_buff *skb,
					    struct Qdisc *q);
void rust_helper_tx_qdisc_set_drop_reason(struct sk_buff *skb);
struct net_device *rust_helper_tx_qdisc_dev(const struct Qdisc *q);
void rust_helper_tx_qdisc_lock(struct Qdisc *q);
void rust_helper_tx_qdisc_unlock(struct Qdisc *q);
void *rust_helper_tx_qdisc_lock_ptr(struct Qdisc *q);
void rust_helper_tx_spin_lock(void *lock);
void rust_helper_tx_spin_unlock(void *lock);
bool rust_helper_tx_nolock_qdisc_empty(const struct Qdisc *q);
bool rust_helper_tx_qdisc_run_begin(struct Qdisc *q);
struct sk_buff *rust_helper_tx_qdisc_run_end(struct Qdisc *q);
int rust_helper_tx_qdisc_enqueue(struct sk_buff *skb, struct Qdisc *q,
				 struct sk_buff **to_free,
				 struct netdev_queue *txq);
struct sk_buff *rust_helper_tx_qdisc_dequeue(struct Qdisc *q);
int rust_helper_tx_qdisc_defer(struct Qdisc *q, struct sk_buff *skb,
			       unsigned long max);
void *rust_helper_tx_qdisc_take_deferred(struct Qdisc *q);
struct sk_buff *rust_helper_tx_llist_skb(void *node);
struct sk_buff *rust_helper_tx_llist_next(struct sk_buff *skb);
unsigned long rust_helper_tx_qdisc_max_burst(void);
bool rust_helper_tx_qdisc_deactivated(const struct Qdisc *q);
bool rust_helper_tx_qdisc_has_next(const struct sk_buff *skb);
void rust_helper_tx_qdisc_free_list(struct sk_buff *skb, struct Qdisc *q,
				    struct netdev_queue *txq,
				    struct net_device *dev);

bool rust_helper_tx_skb_queue_empty(const struct sk_buff_head *head);
struct sk_buff *rust_helper_tx_skb_queue_peek(const struct sk_buff_head *head);
struct sk_buff *rust_helper_tx_skb_queue_dequeue(struct sk_buff_head *head);
void rust_helper_tx_skb_queue_head_init(struct sk_buff_head *head);
void rust_helper_tx_skb_queue_tail(struct sk_buff_head *head,
				   struct sk_buff *skb);
void rust_helper_tx_skb_queue_splice(struct sk_buff_head *src,
				     struct sk_buff_head *dst);

bool rust_helper_tx_xfrm_offload(struct sk_buff *skb);
void rust_helper_tx_qdisc_clear_missed(struct Qdisc *q,
				       const struct netdev_queue *txq);
void rust_helper_tx_qdisc_dequeue_account(struct Qdisc *q,
					  struct sk_buff *skb);
void rust_helper_tx_qdisc_requeue_account(struct Qdisc *q,
					  struct sk_buff *skb);
void rust_helper_tx_qdisc_bstats_update(struct Qdisc *q,
					struct sk_buff *skb);
void rust_helper_tx_qdisc_bstats_cpu_update(struct Qdisc *q,
					    struct sk_buff *skb);
void rust_helper_tx_qdisc_enqueue_bad(struct Qdisc *q, struct sk_buff *skb);
void rust_helper_tx_qdisc_drop(struct sk_buff *skb,
			       struct sk_buff **to_free);
int rust_helper_tx_qdisc_qlen(const struct Qdisc *q);
bool rust_helper_tx_qdisc_may_bulk(const struct Qdisc *q);
int rust_helper_tx_qdisc_bulk_limit(const struct netdev_queue *txq);
void rust_helper_tx_qdisc_trace_dequeue(struct Qdisc *q,
					struct netdev_queue *txq,
					int packets, struct sk_buff *skb);
void rust_helper_tx_qdisc_set_missed(struct Qdisc *q);
void rust_helper_tx_qdisc_schedule(struct Qdisc *q);
int rust_helper_tx_dev_tx_weight(void);
void rust_helper_tx_netif_schedule(struct Qdisc *q);
void rust_helper_tx_rcu_read_lock_bh(void);
void rust_helper_tx_rcu_read_unlock_bh(void);
void rust_helper_tx_local_bh_disable(void);
void rust_helper_tx_local_bh_enable(void);

void rust_helper_tx_qdisc_invalid_queue(struct netlink_ext_ack *extack);
void rust_helper_tx_qdisc_module_failure(struct netlink_ext_ack *extack);
struct Qdisc *rust_helper_tx_qdisc_object_alloc(struct netdev_queue *txq,
						const struct Qdisc_ops *ops);
void rust_helper_tx_qdisc_init_queues(struct Qdisc *q);
void rust_helper_tx_qdisc_init_lock(struct Qdisc *q,
				    const struct Qdisc_ops *ops);
void rust_helper_tx_qdisc_uninit_lock(struct Qdisc *q,
				      const struct Qdisc_ops *ops);
int rust_helper_tx_qdisc_alloc_cpu_bstats(struct Qdisc *q);
int rust_helper_tx_qdisc_alloc_cpu_qstats(struct Qdisc *q);
void rust_helper_tx_qdisc_free_cpu_bstats(struct Qdisc *q);
void rust_helper_tx_qdisc_free_cpu_qstats(struct Qdisc *q);
void rust_helper_tx_qdisc_free_object(struct Qdisc *q);
void rust_helper_tx_qdisc_init_seqlock(struct Qdisc *q,
				       struct net_device *dev);
void rust_helper_tx_qdisc_setup(struct Qdisc *q, struct netdev_queue *txq,
				const struct Qdisc_ops *ops);
void rust_helper_tx_qdisc_hold_device(struct net_device *dev,
				      struct Qdisc *q);
void rust_helper_tx_qdisc_set_refcount(struct Qdisc *q);
struct Qdisc *rust_helper_tx_err_ptr(int error);
bool rust_helper_tx_qdisc_module_get(const struct Qdisc_ops *ops);
void rust_helper_tx_qdisc_module_put(const struct Qdisc_ops *ops);
void rust_helper_tx_qdisc_trace_create(const struct Qdisc_ops *ops,
				       struct net_device *dev, u32 parent);
void rust_helper_tx_qdisc_trace_reset(struct Qdisc *q);
void rust_helper_tx_qdisc_purge(struct Qdisc *q);
void rust_helper_tx_qdisc_reset_counts(struct Qdisc *q);

#ifdef CONFIG_NETWORK_TX_QDISC_KUNIT_TEST

bool rust_helper_tx_test_failure(unsigned int stage);
void rust_network_tx_qdisc_test_fail_next(unsigned int stage);
void rust_network_tx_qdisc_test_reset(void);
unsigned int rust_network_tx_qdisc_test_failure_count(void);

#endif

#endif /* CONFIG_RUST_NETWORK_TX_QDISC */

#endif /* _LINUX_NETWORK_TX_QDISC_RUST_H */
