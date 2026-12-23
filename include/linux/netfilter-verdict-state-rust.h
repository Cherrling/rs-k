/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust netfilter verdict state.
 */

#ifndef _LINUX_NETFILTER_VERDICT_STATE_RUST_H
#define _LINUX_NETFILTER_VERDICT_STATE_RUST_H

#include <linux/list.h>
#include <linux/netfilter.h>
#include <linux/skbuff.h>

#define RUST_NETFILTER_VERDICT_TEST_ENTRY_SLOW 1
#define RUST_NETFILTER_VERDICT_TEST_ENTRY_LIST 2
#define RUST_NETFILTER_VERDICT_TEST_ENTRY_COUNT 2

#define RUST_NETFILTER_VERDICT_TEST_STAGE_ENTRY 0
#define RUST_NETFILTER_VERDICT_TEST_STAGE_DISPATCH 1
#define RUST_NETFILTER_VERDICT_TEST_STAGE_COMPLETE 2
#define RUST_NETFILTER_VERDICT_TEST_STAGE_TAKE 3
#define RUST_NETFILTER_VERDICT_TEST_STAGE_RETURN 4
#define RUST_NETFILTER_VERDICT_TEST_STAGE_RETAIN 5
#define RUST_NETFILTER_VERDICT_TEST_STAGE_DISCARD 6
#define RUST_NETFILTER_VERDICT_TEST_STAGE_SPLICE 7
#define RUST_NETFILTER_VERDICT_TEST_STAGE_COUNT 8

#define RUST_NETFILTER_VERDICT_TEST_TRACE_SLOW_ENTRY 1
#define RUST_NETFILTER_VERDICT_TEST_TRACE_DISPATCH 2
#define RUST_NETFILTER_VERDICT_TEST_TRACE_ACCEPT 3
#define RUST_NETFILTER_VERDICT_TEST_TRACE_DROP 4
#define RUST_NETFILTER_VERDICT_TEST_TRACE_QUEUE 5
#define RUST_NETFILTER_VERDICT_TEST_TRACE_QUEUE_TERMINAL 6
#define RUST_NETFILTER_VERDICT_TEST_TRACE_QUEUE_BYPASS 7
#define RUST_NETFILTER_VERDICT_TEST_TRACE_STOLEN 8
#define RUST_NETFILTER_VERDICT_TEST_TRACE_INVALID 9
#define RUST_NETFILTER_VERDICT_TEST_TRACE_SLOW_COMPLETE 10
#define RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_ENTRY 11
#define RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_TAKE 12
#define RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_RETURN 13
#define RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_RETAIN 14
#define RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_DISCARD 15
#define RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_SPLICE 16
#define RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_COMPLETE 17

#define RUST_NETFILTER_VERDICT_TEST_QUEUE_NONE 0
#define RUST_NETFILTER_VERDICT_TEST_QUEUE_TERMINAL 1
#define RUST_NETFILTER_VERDICT_TEST_QUEUE_BYPASS 2

enum rust_nf_verdict_kind {
	RUST_NF_VERDICT_KIND_DROP = NF_DROP,
	RUST_NF_VERDICT_KIND_ACCEPT = NF_ACCEPT,
	RUST_NF_VERDICT_KIND_QUEUE = NF_QUEUE,
	RUST_NF_VERDICT_KIND_STOLEN = NF_STOLEN,
};

#ifdef CONFIG_RUST_NETFILTER_VERDICT_STATE

unsigned int
rust_helper_nf_verdict_entry_count(const struct nf_hook_entries *entries);
unsigned int rust_helper_nf_verdict_call(const struct nf_hook_entries *entries,
					 unsigned int index,
					 struct sk_buff *skb,
					 struct nf_hook_state *state);
int rust_helper_nf_verdict_queue(struct sk_buff *skb,
				 struct nf_hook_state *state,
				 unsigned int index, unsigned int verdict);
void rust_helper_nf_verdict_drop(struct sk_buff *skb);
void rust_helper_nf_verdict_warn_invalid(void);

void rust_helper_nf_verdict_list_init(struct list_head *head);
struct sk_buff *rust_helper_nf_verdict_list_take_first(struct list_head *head);
void rust_helper_nf_verdict_list_append(struct list_head *head,
					struct sk_buff *skb);
void rust_helper_nf_verdict_list_splice(struct list_head *head,
					struct list_head *sublist);

#ifdef CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST

void rust_nf_verdict_test_reset(void);
void rust_nf_verdict_test_scope(bool isolated);
void rust_nf_verdict_test_capture(bool active);
void rust_nf_verdict_test_suppress_warn(bool active);
void rust_nf_verdict_test_queue_next(unsigned int action);
unsigned int rust_nf_verdict_test_failure_count(void);
unsigned int rust_nf_verdict_test_count(unsigned int entry, unsigned int stage);
unsigned int rust_nf_verdict_test_trace_count(void);
unsigned int rust_nf_verdict_test_trace_at(unsigned int index);

#endif /* CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST */
#endif /* CONFIG_RUST_NETFILTER_VERDICT_STATE */

#endif /* _LINUX_NETFILTER_VERDICT_STATE_RUST_H */
