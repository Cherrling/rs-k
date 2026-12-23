/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_GRO_AGGREGATE_STATE_RUST_H
#define _LINUX_GRO_AGGREGATE_STATE_RUST_H

#include <linux/types.h>
#include <linux/netdevice.h>
#include <net/gro.h>

struct ethhdr;
struct flow_keys;
struct packet_offload;
struct skb_shared_info;

#define RUST_GRO_NAPI_FREE 1
#define RUST_GRO_NAPI_FREE_STOLEN_HEAD 2

#define RUST_GRO_TEST_STAGE_ENTRY 0
#define RUST_GRO_TEST_STAGE_PROGRESS 1
#define RUST_GRO_TEST_STAGE_ROLLBACK 2
#define RUST_GRO_TEST_STAGE_COMPLETE 3
#define RUST_GRO_TEST_STAGE_COUNT 4

#define RUST_GRO_TEST_ENTRY_INIT 1
#define RUST_GRO_TEST_ENTRY_CLEANUP 2
#define RUST_GRO_TEST_ENTRY_SKB_RECEIVE 3
#define RUST_GRO_TEST_ENTRY_SKB_RECEIVE_LIST 4
#define RUST_GRO_TEST_ENTRY_COMPLETE 5
#define RUST_GRO_TEST_ENTRY_FLUSH_CHAIN 6
#define RUST_GRO_TEST_ENTRY_FLUSH 7
#define RUST_GRO_TEST_ENTRY_LIST_PREPARE 8
#define RUST_GRO_TEST_ENTRY_TRY_PULL 9
#define RUST_GRO_TEST_ENTRY_FLUSH_OLDEST 10
#define RUST_GRO_TEST_ENTRY_DEV_RECEIVE 11
#define RUST_GRO_TEST_ENTRY_FIND_RECEIVE 12
#define RUST_GRO_TEST_ENTRY_FIND_COMPLETE 13
#define RUST_GRO_TEST_ENTRY_SKB_FINISH 14
#define RUST_GRO_TEST_ENTRY_RECEIVE_SKB 15
#define RUST_GRO_TEST_ENTRY_NAPI_REUSE 16
#define RUST_GRO_TEST_ENTRY_FRAGS_FINISH 17
#define RUST_GRO_TEST_ENTRY_FRAGS_SKB 18
#define RUST_GRO_TEST_ENTRY_GRO_FRAGS 19
#define RUST_GRO_TEST_ENTRY_COUNT 19

#define RUST_GRO_TEST_TRACE_ENTRY 1
#define RUST_GRO_TEST_TRACE_INIT 2
#define RUST_GRO_TEST_TRACE_INIT_DONE 3
#define RUST_GRO_TEST_TRACE_CLEANUP 4
#define RUST_GRO_TEST_TRACE_CLEANUP_DONE 5
#define RUST_GRO_TEST_TRACE_MERGE 6
#define RUST_GRO_TEST_TRACE_MERGE_DONE 7
#define RUST_GRO_TEST_TRACE_PREPARE 8
#define RUST_GRO_TEST_TRACE_DEV_RECEIVE 9
#define RUST_GRO_TEST_TRACE_COMPLETE 10
#define RUST_GRO_TEST_TRACE_FINISH 11
#define RUST_GRO_TEST_TRACE_FLUSH 12

#ifdef CONFIG_RUST_GRO_AGGREGATE_STATE

void gro_complete(struct gro_node *gro, struct sk_buff *skb);
void __gro_flush_chain(struct gro_node *gro, u32 index, bool flush_old);
void gro_list_prepare(const struct list_head *head, const struct sk_buff *skb);
void gro_try_pull_from_frag0(struct sk_buff *skb);
void gro_flush_oldest(struct gro_node *gro, struct list_head *head);
enum gro_result dev_gro_receive(struct gro_node *gro, struct sk_buff *skb);
gro_result_t gro_skb_finish(struct gro_node *gro, struct sk_buff *skb,
			    gro_result_t ret);
void napi_reuse_skb(struct napi_struct *napi, struct sk_buff *skb);
gro_result_t napi_frags_finish(struct napi_struct *napi, struct sk_buff *skb,
			       gro_result_t ret);
struct sk_buff *napi_frags_skb(struct napi_struct *napi);

void rust_helper_gro_rcu_read_lock(void);
void rust_helper_gro_rcu_read_unlock(void);
void rust_helper_gro_list_init(struct list_head *head);
struct sk_buff *rust_helper_gro_list_first(const struct list_head *head);
struct sk_buff *rust_helper_gro_list_next(const struct list_head *head,
					  const struct sk_buff *skb);
struct sk_buff *rust_helper_gro_list_prev(const struct list_head *head,
					  const struct sk_buff *skb);
struct sk_buff *rust_helper_gro_list_last(const struct list_head *head);
void rust_helper_gro_skb_del_init(struct sk_buff *skb);
void rust_helper_gro_skb_add_head(struct sk_buff *skb, struct list_head *head);
void rust_helper_gro_rx_add_tail(struct gro_node *gro, struct sk_buff *skb);
u32 rust_helper_gro_normal_batch(void);
void rust_helper_gro_rx_deliver(struct gro_node *gro);
void rust_helper_gro_skb_free(struct sk_buff *skb);
void rust_helper_gro_skb_consume(struct sk_buff *skb);

struct packet_offload *rust_helper_gro_offload_first(void);
struct packet_offload *
rust_helper_gro_offload_next(const struct packet_offload *ptype);
bool rust_helper_gro_ptype_has_receive(const struct packet_offload *ptype);
bool rust_helper_gro_ptype_has_complete(const struct packet_offload *ptype);
struct sk_buff *rust_helper_gro_call_receive(struct packet_offload *ptype,
					     struct list_head *head,
					     struct sk_buff *skb);
int rust_helper_gro_call_complete(struct packet_offload *ptype,
				  struct sk_buff *skb);
void rust_helper_gro_warn_complete(const struct packet_offload *ptype);

u32 rust_helper_gro_skb_hash_raw(const struct sk_buff *skb);
struct net_device *rust_helper_gro_skb_dev(const struct sk_buff *skb);
__be16 rust_helper_gro_skb_protocol(const struct sk_buff *skb);
unsigned int rust_helper_gro_dev_hard_header_len(const struct net_device *dev);
unsigned long rust_helper_gro_skb_dev_diff(const struct sk_buff *p,
					   const struct sk_buff *skb);
unsigned long rust_helper_gro_skb_vlan_diff(const struct sk_buff *p,
					    const struct sk_buff *skb);
unsigned long rust_helper_gro_skb_metadata_differs(const struct sk_buff *p,
						   const struct sk_buff *skb);
unsigned long rust_helper_gro_skb_mac_diff(const struct sk_buff *p,
					   const struct sk_buff *skb,
					   unsigned int maclen);
unsigned long rust_helper_gro_skb_slow_diff(const struct sk_buff *p,
					    const struct sk_buff *skb);
void rust_helper_gro_cb_set_same_flow(struct sk_buff *skb, bool same);

int rust_helper_gro_cb_flush(const struct sk_buff *skb);
void rust_helper_gro_cb_set_flush(struct sk_buff *skb, int flush);
u16 rust_helper_gro_cb_proto(const struct sk_buff *skb);
u16 rust_helper_gro_cb_count(const struct sk_buff *skb);
void rust_helper_gro_cb_set_count(struct sk_buff *skb, u16 count);
u8 rust_helper_gro_cb_free(const struct sk_buff *skb);
void rust_helper_gro_cb_set_free(struct sk_buff *skb, u8 free);
u8 rust_helper_gro_cb_same_flow(const struct sk_buff *skb);
struct sk_buff *rust_helper_gro_cb_last(const struct sk_buff *skb);
void rust_helper_gro_cb_set_last(struct sk_buff *skb, struct sk_buff *last);
unsigned long rust_helper_gro_cb_age(const struct sk_buff *skb);
void rust_helper_gro_cb_set_age(struct sk_buff *skb, unsigned long age);
void rust_helper_gro_cb_set_csum(struct sk_buff *skb, __wsum csum);
void rust_helper_gro_cb_set_csum_valid(struct sk_buff *skb, bool valid);
void rust_helper_gro_cb_set_csum_cnt(struct sk_buff *skb, u8 count);
void rust_helper_gro_cb_reset_zeroed(struct sk_buff *skb);

unsigned int rust_helper_gro_offset(const struct sk_buff *skb);
unsigned int rust_helper_gro_len(const struct sk_buff *skb);
unsigned int rust_helper_gro_skb_headlen(const struct sk_buff *skb);
unsigned int rust_helper_gro_skb_len(const struct sk_buff *skb);
unsigned int rust_helper_gro_skb_truesize(const struct sk_buff *skb);
bool rust_helper_gro_skb_pp_recycle(const struct sk_buff *skb);
bool rust_helper_gro_skb_zcopy(const struct sk_buff *skb);
bool rust_helper_gro_skb_encapsulation(const struct sk_buff *skb);
unsigned int rust_helper_gro_skb_max_size(const struct sk_buff *skb);
bool rust_helper_gro_skb_is_gso(const struct sk_buff *skb);
bool rust_helper_gro_skb_is_gso_tcp(const struct sk_buff *skb);
bool rust_helper_gro_skb_head_frag(const struct sk_buff *skb);
bool rust_helper_gro_skb_has_frag_list(const struct sk_buff *skb);
unsigned int rust_helper_gro_shinfo_gso_type(const struct sk_buff *skb);
unsigned int rust_helper_gro_shinfo_gso_segs(const struct sk_buff *skb);
unsigned int rust_helper_gro_shinfo_gso_size(const struct sk_buff *skb);
void rust_helper_gro_shinfo_set_gso_size(struct sk_buff *skb,
					 unsigned int size);
unsigned int rust_helper_gro_shinfo_nr_frags(const struct sk_buff *skb);

unsigned int rust_helper_gro_tail_merge(struct sk_buff *p, struct sk_buff *skb,
					struct sk_buff *last,
					unsigned int offset);
unsigned int rust_helper_gro_stolen_head_merge(struct sk_buff *p,
					       struct sk_buff *skb,
					       struct sk_buff *last,
					       unsigned int headlen,
					       unsigned int offset);
void rust_helper_gro_skb_clear_owner(struct sk_buff *skb);
void rust_helper_gro_trim_frag_head(struct sk_buff *skb, unsigned int eat);
void rust_helper_gro_skb_pull(struct sk_buff *skb, unsigned int len);
void rust_helper_gro_skb_header_release(struct sk_buff *skb);
bool rust_helper_gro_cb_last_is_self(const struct sk_buff *skb);
void rust_helper_gro_set_frag_list(struct sk_buff *p, struct sk_buff *skb);
void rust_helper_gro_set_last_next(struct sk_buff *last, struct sk_buff *skb);
void rust_helper_gro_charge(struct sk_buff *p, struct sk_buff *skb,
			    unsigned int len, unsigned int delta);
void rust_helper_gro_charge_tail(struct sk_buff *last, struct sk_buff *skb,
				 unsigned int len, unsigned int delta);
void rust_helper_gro_list_charge(struct sk_buff *p, struct sk_buff *skb);

bool rust_helper_gro_pskb_may_pull(struct sk_buff *skb, unsigned int len);
void rust_helper_gro_skb_set_network_header(struct sk_buff *skb, int offset);
void rust_helper_gro_skb_reset_mac_len(struct sk_buff *skb);
unsigned int rust_helper_gro_skb_ip_summed(const struct sk_buff *skb);
__wsum rust_helper_gro_skb_csum(const struct sk_buff *skb);
unsigned int rust_helper_gro_skb_csum_level(const struct sk_buff *skb);
long rust_helper_gro_ptr_error(const void *ptr);
bool rust_helper_gro_netif_elide(const struct net_device *dev);
bool rust_helper_gro_test_bit(const struct gro_node *gro, unsigned int bit);
void rust_helper_gro_set_bit(struct gro_node *gro, unsigned int bit);
void rust_helper_gro_clear_bit(struct gro_node *gro, unsigned int bit);
int rust_helper_gro_ffs(unsigned long bits);
unsigned long rust_helper_gro_jiffies(void);
void rust_helper_gro_pull_from_frag0(struct sk_buff *skb, int grow);
void rust_helper_gro_warn_missing_oldest(void);
void rust_helper_gro_skb_clear_encapsulation(struct sk_buff *skb);

bool rust_helper_gro_skb_pfmemalloc(const struct sk_buff *skb);
void rust_helper_gro_reuse_common(struct napi_struct *napi,
				  struct sk_buff *skb);
void rust_helper_gro_skb_reset_slow(struct sk_buff *skb);
bool rust_helper_gro_skb_is_slow(const struct sk_buff *skb);
struct sk_buff *rust_helper_gro_napi_get_skb(const struct napi_struct *napi);
void rust_helper_gro_napi_set_skb(struct napi_struct *napi,
				  struct sk_buff *skb);
void rust_helper_gro_reset_mac_and_offset(struct sk_buff *skb,
					  unsigned int len);
bool rust_helper_gro_skb_may_pull(const struct sk_buff *skb, unsigned int len);
const struct ethhdr *rust_helper_gro_eth_header_slow(struct sk_buff *skb,
						     unsigned int len,
						     unsigned int offset);
const struct ethhdr *rust_helper_gro_eth_from_data(const struct sk_buff *skb);
bool rust_helper_gro_frag0_is_data(const struct sk_buff *skb);
void rust_helper_gro_frag0_advance(struct sk_buff *skb, unsigned int len);
void rust_helper_gro_skb_push_eth(struct sk_buff *skb);
__be16 rust_helper_gro_eth_type_trans(struct sk_buff *skb);
void rust_helper_gro_skb_set_protocol(struct sk_buff *skb, __be16 protocol);
void rust_helper_gro_warn_impossible_skb(const struct napi_struct *napi);
void rust_helper_gro_skb_reset_offset(struct sk_buff *skb, u32 offset);
bool rust_helper_gro_skb_fclone_unavailable(const struct sk_buff *skb);
void rust_helper_gro_free_stolen_head(struct sk_buff *skb);
void rust_helper_gro_kfree_skb(struct sk_buff *skb);
void rust_helper_gro_unref_skb(struct sk_buff *skb);
void rust_helper_gro_napi_kfree_skb(struct sk_buff *skb);
void rust_helper_gro_mark_napi_id(struct sk_buff *skb,
				  const struct gro_node *gro);
void rust_helper_gro_trace_receive_entry(const struct sk_buff *skb);
void rust_helper_gro_trace_receive_exit(gro_result_t ret);
void rust_helper_gro_trace_frags_entry(const struct sk_buff *skb);
void rust_helper_gro_trace_frags_exit(gro_result_t ret);

#ifdef CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST

void rust_gro_aggregate_test_reset(void);
void rust_gro_aggregate_test_scope(bool isolated);
void rust_gro_aggregate_test_capture(bool active);
void rust_gro_aggregate_test_fail_next(u32 entry, u32 stage);
u32 rust_gro_aggregate_test_failure_count(void);
u32 rust_gro_aggregate_test_count(u32 entry, u32 stage);
u32 rust_gro_aggregate_test_trace_count(void);
u32 rust_gro_aggregate_test_trace_at(u32 index);

#endif /* CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_GRO_AGGREGATE_STATE */

#endif /* _LINUX_GRO_AGGREGATE_STATE_RUST_H */
