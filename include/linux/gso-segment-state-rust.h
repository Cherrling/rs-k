/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_GSO_SEGMENT_STATE_RUST_H
#define _LINUX_GSO_SEGMENT_STATE_RUST_H

#include <linux/netdevice.h>
#include <linux/skbuff.h>
#include <net/gso.h>

struct packet_offload;

#define RUST_GSO_TEST_STAGE_ENTRY 0
#define RUST_GSO_TEST_STAGE_PLAN 1
#define RUST_GSO_TEST_STAGE_CREATE 2
#define RUST_GSO_TEST_STAGE_COMPLETE 3
#define RUST_GSO_TEST_STAGE_COUNT 4

#define RUST_GSO_TEST_POINT_ENTRY 0
#define RUST_GSO_TEST_POINT_PLAN 1
#define RUST_GSO_TEST_POINT_CREATE 2
#define RUST_GSO_TEST_POINT_COMMIT 3
#define RUST_GSO_TEST_POINT_COUNT 4

#define RUST_GSO_TEST_ENTRY_ETH 1
#define RUST_GSO_TEST_ENTRY_MAC 2
#define RUST_GSO_TEST_ENTRY_SEGMENT 3
#define RUST_GSO_TEST_ENTRY_NETWORK_LEN 4
#define RUST_GSO_TEST_ENTRY_MAC_LEN 5
#define RUST_GSO_TEST_ENTRY_SEGMENT_LIST 6
#define RUST_GSO_TEST_ENTRY_PLAN 7
#define RUST_GSO_TEST_ENTRY_COUNT 7

#define RUST_GSO_TEST_TRACE_ENTRY 1
#define RUST_GSO_TEST_TRACE_PLAN 2
#define RUST_GSO_TEST_TRACE_CREATE 3
#define RUST_GSO_TEST_TRACE_COMMIT 4

#ifdef CONFIG_RUST_GSO_SEGMENT_STATE

void rust_helper_gso_rcu_read_lock(void);
void rust_helper_gso_rcu_read_unlock(void);
struct packet_offload *rust_helper_gso_offload_first(void);
struct packet_offload *
rust_helper_gso_offload_next(const struct packet_offload *ptype);
__be16 rust_helper_gso_offload_type(const struct packet_offload *ptype);
bool rust_helper_gso_offload_has_gso(const struct packet_offload *ptype);
struct sk_buff *rust_helper_gso_offload_call(struct packet_offload *ptype,
					     struct sk_buff *skb,
					     netdev_features_t features);

__be16 rust_helper_gso_network_protocol(struct sk_buff *skb, int *depth);
void rust_helper_gso_skb_pull(struct sk_buff *skb, unsigned int len);
void rust_helper_gso_skb_restore_mac(struct sk_buff *skb);
void rust_helper_gso_skb_push(struct sk_buff *skb, unsigned int len);
unsigned int rust_helper_gso_skb_headlen(const struct sk_buff *skb);
unsigned int rust_helper_gso_skb_headroom(const struct sk_buff *skb);
int rust_helper_gso_skb_cow_head(struct sk_buff *skb, unsigned int headroom);
void rust_helper_gso_reset_mac_header(struct sk_buff *skb);
void rust_helper_gso_reset_mac_len(struct sk_buff *skb);
void rust_helper_gso_warn_bad_offload(const struct sk_buff *skb);

unsigned int rust_helper_gso_transport_header_offset(const struct sk_buff *skb);
unsigned int rust_helper_gso_network_header_offset(const struct sk_buff *skb);
unsigned int rust_helper_gso_mac_header_offset(const struct sk_buff *skb);
unsigned int
rust_helper_gso_inner_transport_header_offset(const struct sk_buff *skb);
unsigned int rust_helper_gso_tcp_header_len(const struct sk_buff *skb);
unsigned int rust_helper_gso_inner_tcp_header_len(const struct sk_buff *skb);
bool rust_helper_gso_skb_is_sctp(const struct sk_buff *skb);

netdev_features_t rust_helper_gso_dev_features(const struct net_device *dev);
netdev_features_t
rust_helper_gso_dev_partial_features(const struct net_device *dev);
bool rust_helper_gso_skb_gso_ok(struct sk_buff *skb,
				netdev_features_t features);
bool rust_helper_gso_net_gso_ok(netdev_features_t features, int gso_type);
void rust_helper_gso_cb_reset(struct sk_buff *skb);
void rust_helper_gso_cb_set_data_offset(struct sk_buff *skb, int offset);
void rust_helper_gso_cb_set_csum(struct sk_buff *skb, __wsum csum,
				 unsigned int start);
struct sk_buff *rust_helper_gso_error(int error);
bool rust_helper_gso_is_error(const void *pointer);

struct skb_shared_info *rust_helper_gso_shinfo(const struct sk_buff *skb);
int rust_helper_gso_tnl_header_len(const struct sk_buff *skb);
unsigned int rust_helper_gso_mac_offset_from_data(const struct sk_buff *skb);
struct sk_buff *rust_helper_gso_skb_next(const struct sk_buff *skb);
void rust_helper_gso_skb_set_next(struct sk_buff *skb, struct sk_buff *next);
void rust_helper_gso_skb_set_prev(struct sk_buff *skb, struct sk_buff *prev);
int rust_helper_gso_skb_ip_summed(const struct sk_buff *skb);
void rust_helper_gso_skb_set_ip_summed(struct sk_buff *skb, int value);
bool rust_helper_gso_skb_encapsulation(const struct sk_buff *skb);
struct net_device *rust_helper_gso_skb_dev(const struct sk_buff *skb);
unsigned short rust_helper_gso_skb_transport_header(const struct sk_buff *skb);
void rust_helper_gso_skb_add_transport_header(struct sk_buff *skb, int offset);
bool rust_helper_gso_skb_head_frag(const struct sk_buff *skb);
bool rust_helper_gso_skb_remcsum_offload(const struct sk_buff *skb);
unsigned int rust_helper_gso_skb_network_header_len(const struct sk_buff *skb);
unsigned int rust_helper_gso_skb_end_offset(const struct sk_buff *skb);
void rust_helper_gso_skb_push_network_offset(struct sk_buff *skb,
					     unsigned int offset);
void rust_helper_gso_skb_reserve(struct sk_buff *skb, unsigned int len);
void *rust_helper_gso_skb_put(struct sk_buff *skb, unsigned int len);
void *rust_helper_gso_skb_put_raw(struct sk_buff *skb, unsigned int len);

struct sk_buff *rust_helper_gso_skb_alloc(unsigned int size, int flags,
					  gfp_t gfp_mask);
int rust_helper_gso_skb_alloc_rx_flag(const struct sk_buff *skb);
int rust_helper_gso_skb_unclone(struct sk_buff *skb, gfp_t gfp_mask);
bool rust_helper_gso_skb_shared(const struct sk_buff *skb);
struct sk_buff *rust_helper_gso_skb_clone(struct sk_buff *skb, gfp_t gfp_mask);
void rust_helper_gso_skb_consume(struct sk_buff *skb);
void rust_helper_gso_skb_free(struct sk_buff *skb);
void rust_helper_gso_skb_free_list(struct sk_buff *skb);
void rust_helper_gso_skb_get(struct sk_buff *skb);
void rust_helper_gso_skb_release_head_state(struct sk_buff *skb);
void rust_helper_gso_skb_copy_header(struct sk_buff *new,
				     const struct sk_buff *old);
void rust_helper_gso_skb_headers_offset_update(struct sk_buff *skb, int off);
void rust_helper_gso_skb_copy_linear_offset(const struct sk_buff *source,
					    int offset, void *destination,
					    unsigned int len);
int rust_helper_gso_skb_trim(struct sk_buff *skb, unsigned int len);
int rust_helper_gso_skb_orphan_frags(struct sk_buff *skb, gfp_t gfp_mask);
int rust_helper_gso_skb_zerocopy_clone(struct sk_buff *destination,
				       struct sk_buff *source, gfp_t gfp_mask);
bool rust_helper_gso_skb_needs_linearize(struct sk_buff *skb,
					 netdev_features_t features);
int rust_helper_gso_skb_linearize(struct sk_buff *skb);
bool rust_helper_gso_skb_can_checksum(netdev_features_t features,
				      __be16 protocol);
int rust_helper_gso_skb_copy_bits(const struct sk_buff *skb, int offset,
				  void *destination, int len);
__wsum rust_helper_gso_skb_copy_and_csum_bits(const struct sk_buff *skb,
					      int offset, u8 *destination,
					      int len);
__wsum rust_helper_gso_skb_checksum(const struct sk_buff *skb, int offset,
				    int len, __wsum csum);
bool rust_helper_gso_skb_has_shared_frag(const struct sk_buff *skb);
void rust_helper_gso_reset_gso(struct sk_buff *skb);

unsigned int rust_helper_gso_frag_size_at(const struct sk_buff *skb, int index);
void rust_helper_gso_frag_copy(struct sk_buff *destination,
			       int destination_index,
			       const struct sk_buff *source, int source_index);
void rust_helper_gso_head_frag_copy(struct sk_buff *destination,
				    int destination_index,
				    struct sk_buff *source);
void rust_helper_gso_frag_ref_at(struct sk_buff *skb, int index);
void rust_helper_gso_frag_off_add(struct sk_buff *skb, int index,
				  unsigned int offset);
void rust_helper_gso_frag_size_sub(struct sk_buff *skb, int index,
				   unsigned int len);
void rust_helper_gso_add_frag(struct sk_buff *skb);
bool rust_helper_gso_destructor_is_sock_wfree(const struct sk_buff *skb);
void rust_helper_gso_swap_sock_ownership(struct sk_buff *tail,
					 struct sk_buff *head);
void rust_helper_gso_debug_warn(bool condition);
void __noreturn rust_helper_gso_bug(void);
void rust_helper_gso_warn_too_many_frags(unsigned int pos, unsigned int mss);

#ifdef CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST

void rust_gso_segment_test_reset(void);
void rust_gso_segment_test_scope(bool isolated);
void rust_gso_segment_test_capture(bool active);
void rust_gso_segment_test_fail_next(unsigned int entry, unsigned int point);
unsigned int rust_gso_segment_test_failure_count(void);
unsigned int rust_gso_segment_test_count(unsigned int entry,
					 unsigned int stage);
unsigned int rust_gso_segment_test_trace_count(void);
unsigned int rust_gso_segment_test_trace_at(unsigned int index);

#endif /* CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST */
#endif /* CONFIG_RUST_GSO_SEGMENT_STATE */

#endif /* _LINUX_GSO_SEGMENT_STATE_RUST_H */
