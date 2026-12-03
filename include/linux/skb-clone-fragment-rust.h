/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Internal helpers for native Rust skb clone and fragment state.
 */

#ifndef _LINUX_SKB_CLONE_FRAGMENT_RUST_H
#define _LINUX_SKB_CLONE_FRAGMENT_RUST_H

#include <linux/skbuff.h>
#include <linux/skbuff_ref.h>
#include <linux/types.h>

#ifdef CONFIG_RUST_SKB_CLONE_FRAGMENT

/*
 * Clone-copy transition points.
 */
#define RUST_SKB_CLONE_TEST_COPY_ENTRY 0
#define RUST_SKB_CLONE_TEST_COPY_SIZE 1
#define RUST_SKB_CLONE_TEST_COPY_ALLOC 2
#define RUST_SKB_CLONE_TEST_COPY_RESERVE 3
#define RUST_SKB_CLONE_TEST_COPY_PUT 4
#define RUST_SKB_CLONE_TEST_COPY_LINEAR 5
#define RUST_SKB_CLONE_TEST_COPY_ACCOUNTING 6
#define RUST_SKB_CLONE_TEST_COPY_ORPHAN 7
#define RUST_SKB_CLONE_TEST_COPY_ZCOPY 8
#define RUST_SKB_CLONE_TEST_COPY_FRAGS 9
#define RUST_SKB_CLONE_TEST_COPY_FRAG_REF 10
#define RUST_SKB_CLONE_TEST_COPY_FRAG_FLAGS 11
#define RUST_SKB_CLONE_TEST_COPY_FRAG_LIST 12
#define RUST_SKB_CLONE_TEST_COPY_FRAG_LIST_REF 13
#define RUST_SKB_CLONE_TEST_COPY_HEADER 14
#define RUST_SKB_CLONE_TEST_COPY_PUBLISH 15

/*
 * Head-expansion transition points.
 */
#define RUST_SKB_EXPAND_TEST_ENTRY 16
#define RUST_SKB_EXPAND_TEST_VALIDATE 17
#define RUST_SKB_EXPAND_TEST_DOWNGRADE 18
#define RUST_SKB_EXPAND_TEST_PFMEMALLOC 19
#define RUST_SKB_EXPAND_TEST_SIZE 20
#define RUST_SKB_EXPAND_TEST_ALLOC 21
#define RUST_SKB_EXPAND_TEST_LINEAR_COPY 22
#define RUST_SKB_EXPAND_TEST_SHINFO_COPY 23
#define RUST_SKB_EXPAND_TEST_CLONED 24
#define RUST_SKB_EXPAND_TEST_ORPHAN 25
#define RUST_SKB_EXPAND_TEST_ZCOPY 26
#define RUST_SKB_EXPAND_TEST_FRAG_REF 27
#define RUST_SKB_EXPAND_TEST_FRAG_LIST_REF 28
#define RUST_SKB_EXPAND_TEST_RELEASE_DATA 29
#define RUST_SKB_EXPAND_TEST_FREE_HEAD 30
#define RUST_SKB_EXPAND_TEST_TRUESIZE 31

/*
 * Full-copy expansion transition points.
 */
#define RUST_SKB_COPY_EXPAND_TEST_ENTRY 32
#define RUST_SKB_COPY_EXPAND_TEST_READABLE 33
#define RUST_SKB_COPY_EXPAND_TEST_GSO 34
#define RUST_SKB_COPY_EXPAND_TEST_ALLOC 35
#define RUST_SKB_COPY_EXPAND_TEST_RESERVE 36
#define RUST_SKB_COPY_EXPAND_TEST_PUT 37
#define RUST_SKB_COPY_EXPAND_TEST_HEAD_COPY 38
#define RUST_SKB_COPY_EXPAND_TEST_DATA_COPY 39
#define RUST_SKB_COPY_EXPAND_TEST_HEADER 40
#define RUST_SKB_COPY_EXPAND_TEST_OFFSETS 41
#define RUST_SKB_COPY_EXPAND_TEST_PUBLISH 42
#define RUST_SKB_COPY_EXPAND_TEST_ROLLBACK 43

/*
 * Fragmentation-split transition points.
 */
#define RUST_SKB_SPLIT_TEST_ENTRY 44
#define RUST_SKB_SPLIT_TEST_DOWNGRADE 45
#define RUST_SKB_SPLIT_TEST_FLAGS 46
#define RUST_SKB_SPLIT_TEST_ZCOPY 47
#define RUST_SKB_SPLIT_TEST_HEADER_DECISION 48
#define RUST_SKB_SPLIT_TEST_HEADER_COPY 49
#define RUST_SKB_SPLIT_TEST_HEADER_FRAGS 50
#define RUST_SKB_SPLIT_TEST_HEADER_PUBLISH 51
#define RUST_SKB_SPLIT_TEST_PAGED_DECISION 52
#define RUST_SKB_SPLIT_TEST_PAGED_SCAN 53
#define RUST_SKB_SPLIT_TEST_PAGED_FULL 54
#define RUST_SKB_SPLIT_TEST_PAGED_PARTIAL_REF 55
#define RUST_SKB_SPLIT_TEST_PAGED_PARTIAL_ADJUST 56
#define RUST_SKB_SPLIT_TEST_PAGED_COUNTS 57
#define RUST_SKB_SPLIT_TEST_PAGED_UNREADABLE 58
#define RUST_SKB_SPLIT_TEST_PUBLISH 59

/*
 * Fragment-shift transition points.
 */
#define RUST_SKB_SHIFT_TEST_ENTRY 60
#define RUST_SKB_SHIFT_TEST_HEADLEN 61
#define RUST_SKB_SHIFT_TEST_ZCOPY 62
#define RUST_SKB_SHIFT_TEST_SNAPSHOT 63
#define RUST_SKB_SHIFT_TEST_COALESCE 64
#define RUST_SKB_SHIFT_TEST_PARTIAL_UNCLONE 65
#define RUST_SKB_SHIFT_TEST_PARTIAL_ADJUST 66
#define RUST_SKB_SHIFT_TEST_CAPACITY 67
#define RUST_SKB_SHIFT_TEST_UNCLONE 68
#define RUST_SKB_SHIFT_TEST_TRANSFER_LOOP 69
#define RUST_SKB_SHIFT_TEST_FULL_FRAG 70
#define RUST_SKB_SHIFT_TEST_PARTIAL_FRAG 71
#define RUST_SKB_SHIFT_TEST_TARGET_PUBLISH 72
#define RUST_SKB_SHIFT_TEST_MERGE 73
#define RUST_SKB_SHIFT_TEST_COMPACT 74
#define RUST_SKB_SHIFT_TEST_INVARIANT 75
#define RUST_SKB_SHIFT_TEST_CHECKSUM 76
#define RUST_SKB_SHIFT_TEST_SHARED_FLAGS 77
#define RUST_SKB_SHIFT_TEST_LENGTHS 78
#define RUST_SKB_SHIFT_TEST_PUBLISH 79
#define RUST_SKB_SHIFT_TEST_STAGE_COUNT 80

/*
 * Layout and branch primitives.
 */
const struct skb_shared_info *
rust_helper_skb_clone_frag_shinfo(const struct sk_buff *skb);
struct skb_shared_info *
rust_helper_skb_clone_frag_shinfo_mut(struct sk_buff *skb);
unsigned int rust_helper_skb_clone_frag_headlen(const struct sk_buff *skb);
unsigned int rust_helper_skb_clone_frag_headroom(const struct sk_buff *skb);
unsigned int rust_helper_skb_clone_frag_end_offset(const struct sk_buff *skb);
unsigned int rust_helper_skb_clone_frag_shinfo_prefix(unsigned int nr_frags);
int rust_helper_skb_clone_frag_alloc_rx_flag(const struct sk_buff *skb);
bool rust_helper_skb_clone_frag_is_readable(const struct sk_buff *skb);
bool rust_helper_skb_clone_frag_unreadable(const struct sk_buff *skb);
bool rust_helper_skb_clone_frag_has_frag_list(const struct sk_buff *skb);
bool rust_helper_skb_clone_frag_has_zcopy(struct sk_buff *skb);
bool rust_helper_skb_clone_frag_zcopy_managed(const struct sk_buff *skb);
bool rust_helper_skb_clone_frag_same_pp(const struct sk_buff *first,
					const struct sk_buff *second);
bool rust_helper_skb_clone_frag_same_decrypted(const struct sk_buff *first,
					       const struct sk_buff *second);
bool rust_helper_skb_clone_frag_can_coalesce(struct sk_buff *skb, int index,
					     netmem_ref netmem, int offset);

/*
 * Allocation, copy, and rollback primitives.
 */
void *rust_helper_skb_clone_frag_alloc_head(unsigned int *size, gfp_t gfp_mask,
					    int node, struct sk_buff *skb);
unsigned int rust_helper_skb_clone_frag_with_overhead(unsigned int size);
void rust_helper_skb_clone_frag_free_head(void *data);
void rust_helper_skb_clone_frag_free_old_head(struct sk_buff *skb);
void rust_helper_skb_clone_frag_prepare_copy(struct sk_buff *skb,
					     unsigned int headroom,
					     unsigned int len);
void rust_helper_skb_clone_frag_put(struct sk_buff *skb, unsigned int len);
void rust_helper_skb_clone_frag_copy_head(const struct sk_buff *source,
					  void *destination,
					  unsigned int offset);
void rust_helper_skb_clone_frag_copy_linear(const struct sk_buff *source,
					    void *destination,
					    unsigned int len);
void rust_helper_skb_clone_frag_copy_linear_offset(const struct sk_buff *source,
						   unsigned int offset,
						   void *destination,
						   unsigned int len);
int rust_helper_skb_clone_frag_orphan(struct sk_buff *skb, gfp_t gfp_mask);
int rust_helper_skb_clone_frag_zcopy_clone(struct sk_buff *destination,
					   struct sk_buff *source,
					   gfp_t gfp_mask);
void rust_helper_skb_clone_frag_get_net_zcopy(struct sk_buff *skb);
void rust_helper_skb_clone_frag_ref_index(struct sk_buff *skb, int index);
void rust_helper_skb_clone_frag_unref_index(struct sk_buff *skb, int index);
void rust_helper_skb_clone_frag_unref_pointer(skb_frag_t *frag, bool recycle);
void rust_helper_skb_clone_frag_skb_get(struct sk_buff *skb);
bool rust_helper_skb_clone_frag_adjust_truesize(const struct sk_buff *skb);

/*
 * State publication primitives.
 */
void rust_helper_skb_clone_frag_add_offsets(struct sk_buff *skb,
					    long data_offset,
					    unsigned int tail_offset);
void rust_helper_skb_clone_frag_set_end_offset(struct sk_buff *skb,
					       unsigned int offset);
void rust_helper_skb_clone_frag_set_dataref(struct sk_buff *skb);
void rust_helper_skb_clone_frag_set_tail_pointer(struct sk_buff *skb,
						 unsigned int offset);
void rust_helper_skb_clone_frag_headers_update(struct sk_buff *skb, int offset);
void rust_helper_skb_clone_frag_set_ip_summed(struct sk_buff *skb, int value);
void rust_helper_skb_clone_frag_set_unreadable(struct sk_buff *skb);
void rust_helper_skb_clone_frag_len_add(struct sk_buff *skb, int delta);
void rust_helper_skb_clone_frag_downgrade_managed(struct sk_buff *skb);
int rust_helper_skb_clone_frag_unclone_keep(struct sk_buff *skb);
void rust_helper_skb_clone_frag_check_shift(const struct sk_buff *target,
					    const struct sk_buff *source);

#ifdef CONFIG_SKB_CLONE_FRAGMENT_KUNIT_TEST
void rust_skb_clone_fragment_test_reset(void);
void rust_skb_clone_fragment_test_fail_next(unsigned int stage);
int rust_skb_clone_fragment_test_count(unsigned int stage);
int rust_skb_clone_fragment_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_SKB_CLONE_FRAGMENT */

#endif /* _LINUX_SKB_CLONE_FRAGMENT_RUST_H */
