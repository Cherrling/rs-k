/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Internal helpers for the native Rust skb fragment lifecycle.
 */

#ifndef _LINUX_SKB_FRAGMENT_LIFECYCLE_RUST_H
#define _LINUX_SKB_FRAGMENT_LIFECYCLE_RUST_H

#include <linux/gfp_types.h>
#include <linux/mm_types_task.h>
#include <linux/skbuff.h>
#include <linux/types.h>

struct bpf_prog;
struct page;
struct page_pool;

#ifdef CONFIG_RUST_SKB_FRAGMENT_LIFECYCLE

/*
 * RX fragment coalescing checkpoints.
 */
#define RUST_SKB_FRAGMENT_TEST_COALESCE_ENTRY 0
#define RUST_SKB_FRAGMENT_TEST_COALESCE_WARN 1
#define RUST_SKB_FRAGMENT_TEST_COALESCE_FRAG 2
#define RUST_SKB_FRAGMENT_TEST_COALESCE_LENGTHS 3
#define RUST_SKB_FRAGMENT_TEST_COALESCE_PUBLISH 4

/*
 * Socket page-fragment refill checkpoints.
 */
#define RUST_SKB_FRAGMENT_TEST_REFILL_ENTRY 5
#define RUST_SKB_FRAGMENT_TEST_REFILL_EXISTING 6
#define RUST_SKB_FRAGMENT_TEST_REFILL_RESET 7
#define RUST_SKB_FRAGMENT_TEST_REFILL_HIGH_DECISION 8
#define RUST_SKB_FRAGMENT_TEST_REFILL_HIGH_ALLOC 9
#define RUST_SKB_FRAGMENT_TEST_REFILL_HIGH_SUCCESS 10
#define RUST_SKB_FRAGMENT_TEST_REFILL_ZERO_ALLOC 11
#define RUST_SKB_FRAGMENT_TEST_REFILL_ZERO_SUCCESS 12

/*
 * Page-fragment append checkpoints.
 */
#define RUST_SKB_FRAGMENT_TEST_APPEND_ENTRY 13
#define RUST_SKB_FRAGMENT_TEST_APPEND_COALESCE 14
#define RUST_SKB_FRAGMENT_TEST_APPEND_DOWNGRADE 15
#define RUST_SKB_FRAGMENT_TEST_APPEND_GET_PAGE 16
#define RUST_SKB_FRAGMENT_TEST_APPEND_FILL 17
#define RUST_SKB_FRAGMENT_TEST_APPEND_PUBLISH 18
#define RUST_SKB_FRAGMENT_TEST_APPEND_LIMIT 19

/*
 * Paged skb allocation checkpoints.
 */
#define RUST_SKB_FRAGMENT_TEST_ALLOC_ENTRY 20
#define RUST_SKB_FRAGMENT_TEST_ALLOC_VALIDATE 21
#define RUST_SKB_FRAGMENT_TEST_ALLOC_SKB 22
#define RUST_SKB_FRAGMENT_TEST_ALLOC_HIGH_TRIAL 23
#define RUST_SKB_FRAGMENT_TEST_ALLOC_HIGH_FAILURE 24
#define RUST_SKB_FRAGMENT_TEST_ALLOC_ZERO 25
#define RUST_SKB_FRAGMENT_TEST_ALLOC_FILL 26
#define RUST_SKB_FRAGMENT_TEST_ALLOC_PUBLISH 27

/*
 * Page-pool copy-on-write checkpoints.
 */
#define RUST_SKB_FRAGMENT_TEST_COW_ENTRY 28
#define RUST_SKB_FRAGMENT_TEST_COW_VALIDATE 29
#define RUST_SKB_FRAGMENT_TEST_COW_HEAD_ALLOC 30
#define RUST_SKB_FRAGMENT_TEST_COW_BUILD_SKB 31
#define RUST_SKB_FRAGMENT_TEST_COW_RESERVE 32
#define RUST_SKB_FRAGMENT_TEST_COW_COPY_HEADER 33
#define RUST_SKB_FRAGMENT_TEST_COW_COPY_LINEAR 34
#define RUST_SKB_FRAGMENT_TEST_COW_HEADERS 35
#define RUST_SKB_FRAGMENT_TEST_COW_FRAG_DECISION 36
#define RUST_SKB_FRAGMENT_TEST_COW_FRAG_ALLOC 37
#define RUST_SKB_FRAGMENT_TEST_COW_FRAG_ADD 38
#define RUST_SKB_FRAGMENT_TEST_COW_FRAG_COPY 39
#define RUST_SKB_FRAGMENT_TEST_COW_PUBLISH 40

/*
 * XDP copy-on-write checkpoints.
 */
#define RUST_SKB_FRAGMENT_TEST_XDP_ENTRY 41
#define RUST_SKB_FRAGMENT_TEST_XDP_CAPABILITY 42
#define RUST_SKB_FRAGMENT_TEST_XDP_REJECT 43
#define RUST_SKB_FRAGMENT_TEST_XDP_DISPATCH 44
#define RUST_SKB_FRAGMENT_TEST_STAGE_COUNT 45

/*
 * RX fragment and generic page-fragment primitives.
 */
struct skb_shared_info *
rust_helper_skb_fragment_shinfo(const struct sk_buff *skb);
int rust_helper_skb_fragment_nr_frags(const struct sk_buff *skb);
void rust_helper_skb_fragment_size_add(struct sk_buff *skb, int index,
				       int size);
void rust_helper_skb_fragment_check_size(int size, unsigned int truesize);
bool rust_helper_skb_fragment_can_coalesce(struct sk_buff *skb, int index,
					   const struct page *page, int offset);
void rust_helper_skb_fragment_downgrade(struct sk_buff *skb);
void rust_helper_skb_fragment_get_page(struct page *page);
void rust_helper_skb_fragment_put_page(struct page *page);
void rust_helper_skb_fragment_fill(struct sk_buff *skb, int index,
				   struct page *page, int offset, int size);
unsigned long rust_helper_skb_fragment_max_data(int order);
unsigned long rust_helper_skb_fragment_order_size(int order);
unsigned long rust_helper_skb_fragment_page_align(unsigned long size);
gfp_t rust_helper_skb_fragment_high_order_gfp(gfp_t gfp);
struct sk_buff *rust_helper_skb_fragment_alloc_skb(unsigned long header_len,
						   gfp_t gfp);
struct page *rust_helper_skb_fragment_alloc_pages(gfp_t gfp,
						  unsigned int order);
struct page *rust_helper_skb_fragment_alloc_page(gfp_t gfp);
void rust_helper_skb_fragment_truesize_add(struct sk_buff *skb,
					   unsigned long size);
void rust_helper_skb_fragment_kfree_skb(struct sk_buff *skb);

/*
 * Page-pool allocation and skb publication primitives.
 */
bool rust_helper_skb_fragment_xdp_has_frags(const struct bpf_prog *prog);
unsigned int rust_helper_skb_fragment_xdp_headroom(void);
unsigned int rust_helper_skb_fragment_max_frags(void);
unsigned int rust_helper_skb_fragment_max_head(unsigned int headroom);
unsigned int rust_helper_skb_fragment_head_align(unsigned int size);
#ifdef CONFIG_PAGE_POOL
void *rust_helper_skb_fragment_page_pool_alloc_va(struct page_pool *pool,
						  unsigned int *truesize);
struct sk_buff *rust_helper_skb_fragment_build_pool_skb(void *data,
							unsigned int truesize);
void rust_helper_skb_fragment_page_pool_free_va(struct page_pool *pool,
						void *data);
void rust_helper_skb_fragment_reserve(struct sk_buff *skb,
				      unsigned int headroom);
void rust_helper_skb_fragment_copy_header(struct sk_buff *destination,
					  const struct sk_buff *source);
void rust_helper_skb_fragment_mark_recycle(struct sk_buff *skb);
int rust_helper_skb_fragment_copy_bits(const struct sk_buff *source,
				       unsigned int offset, void *destination,
				       unsigned int size);
void rust_helper_skb_fragment_put(struct sk_buff *skb, unsigned int size);
int rust_helper_skb_fragment_headroom(const struct sk_buff *skb);
void rust_helper_skb_fragment_headers_update(struct sk_buff *skb, int offset);
struct page *rust_helper_skb_fragment_page_pool_alloc(struct page_pool *pool,
						      unsigned int *offset,
						      unsigned int *truesize);
void rust_helper_skb_fragment_add_rx_frag(struct sk_buff *skb, int index,
					  struct page *page, int offset,
					  int size, unsigned int truesize);
void *rust_helper_skb_fragment_page_address(struct page *page);
void rust_helper_skb_fragment_consume_skb(struct sk_buff *skb);
#endif

/*
 * Socket page-fragment layout and allocator primitives.
 */
struct page *rust_helper_skb_fragment_pfrag_page(const struct page_frag *pfrag);
void rust_helper_skb_fragment_pfrag_set_page(struct page_frag *pfrag,
					     struct page *page);
unsigned int
rust_helper_skb_fragment_pfrag_offset(const struct page_frag *pfrag);
void rust_helper_skb_fragment_pfrag_set_offset(struct page_frag *pfrag,
					       unsigned int offset);
unsigned int rust_helper_skb_fragment_pfrag_size(const struct page_frag *pfrag);
void rust_helper_skb_fragment_pfrag_set_size(struct page_frag *pfrag,
					     unsigned int size);
int rust_helper_skb_fragment_page_ref_count(const struct page *page);
unsigned int rust_helper_skb_fragment_page_order(void);
bool rust_helper_skb_fragment_high_order_disabled(void);
gfp_t rust_helper_skb_fragment_refill_gfp(gfp_t gfp);
struct page *rust_helper_skb_fragment_refill_pages(gfp_t gfp,
						   unsigned int order);
struct page *rust_helper_skb_fragment_refill_page(gfp_t gfp);

#ifdef CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST
void rust_skb_fragment_test_reset(void);
void rust_skb_fragment_test_fail_next(unsigned int stage);
void rust_skb_fragment_test_force_high_order_failure(void);
void rust_skb_fragment_test_force_xdp_frags(void);
int rust_skb_fragment_test_count(unsigned int stage);
int rust_skb_fragment_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_SKB_FRAGMENT_LIFECYCLE */

#endif /* _LINUX_SKB_FRAGMENT_LIFECYCLE_RUST_H */
