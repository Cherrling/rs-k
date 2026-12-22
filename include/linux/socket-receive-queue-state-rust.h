/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SOCKET_RECEIVE_QUEUE_STATE_RUST_H
#define _LINUX_SOCKET_RECEIVE_QUEUE_STATE_RUST_H

#include <linux/skbuff.h>
#include <linux/types.h>
#include <net/sock.h>

#define RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_ENTRY 0
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_PROGRESS 1
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_ROLLBACK 2
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_COMPLETE 3
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_COUNT 4

#define RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_RCV_SKB 1
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_RCV_REASON 2
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_RECEIVE_SKB 3
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_PURGE 4
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_HEAD 5
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_TAIL 6
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_COALESCE 7
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_COUNT 7

#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_RMEM_ACCOUNT 1
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_RMEM_DELTA 2
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_RMEM_SCHEDULE 3
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_RMEM_PFMEMALLOC 4
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_FULL 5
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DROP_INC 6
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_TRACE 7
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DEV_CLEAR 8
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_OWNER_SET 9
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DST_FORCE 10
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_LOCK 11
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DROPCOUNT 12
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_INSERT 13
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_UNLOCK 14
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DATA_READY 15
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_FILTER 16
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_FILTER_TRIM 17
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_RESULT 18
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_LOCK 19
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_OWNED 20
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_BACKLOG_CALL 21
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_BACKLOG_ADD 22
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_BACKLOG_DROP 23
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DROP 24
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_REF_DROP 25
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_PURGE_EMPTY 26
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_PURGE_INIT 27
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_PURGE_SPLICE 28
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_PURGE_DEQUEUE 29
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_PURGE_FREE 30
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_CLONE 31
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_PP 32
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_READABLE 33
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_LINEAR 34
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_FRAG_LIST 35
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_ZCOPY 36
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_HEAD 37
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_FRAGS 38
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_SHARED 39
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_REFS 40
#define RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_UPDATE 41

int __sock_queue_rcv_skb(struct sock *sk, struct sk_buff *skb);
enum skb_drop_reason sock_queue_rcv_skb_reason(struct sock *sk,
					       struct sk_buff *skb);
int __sk_receive_skb(struct sock *sk, struct sk_buff *skb, const int nested,
		     unsigned int trim_cap, bool refcounted);
void skb_queue_purge_reason(struct sk_buff_head *list,
			    enum skb_drop_reason reason);
void skb_queue_head(struct sk_buff_head *list, struct sk_buff *newsk);
void skb_queue_tail(struct sk_buff_head *list, struct sk_buff *newsk);
bool skb_try_coalesce(struct sk_buff *to, struct sk_buff *from,
		      bool *fragstolen, int *delta_truesize);

#ifdef CONFIG_RUST_SOCKET_RECEIVE_QUEUE_STATE

#define RUST_SOCKET_RECEIVE_QUEUE_SK_MEM_RECV 1

int rust_helper_socket_receive_queue_rmem_alloc(const struct sock *sk);
int rust_helper_socket_receive_queue_rcvbuf(const struct sock *sk);
int rust_helper_socket_receive_queue_backlog_len(const struct sock *sk);
bool rust_helper_socket_receive_queue_has_account(struct sock *sk);
int rust_helper_socket_receive_queue_forward_alloc(const struct sock *sk);
bool rust_helper_socket_receive_queue_skb_pfmemalloc(const struct sk_buff *skb);
bool rust_helper_socket_receive_queue_sock_dead(const struct sock *sk);
bool rust_helper_socket_receive_queue_sock_memalloc(const struct sock *sk);
void rust_helper_socket_receive_queue_drops_inc(struct sock *sk);
void rust_helper_socket_receive_queue_trace_full(struct sock *sk,
						 struct sk_buff *skb);
void rust_helper_socket_receive_queue_clear_dev(struct sk_buff *skb);
void rust_helper_socket_receive_queue_set_owner_r(struct sk_buff *skb,
						  struct sock *sk);
void rust_helper_socket_receive_queue_force_dst(struct sk_buff *skb);
void rust_helper_socket_receive_queue_set_dropcount(const struct sock *sk,
						    struct sk_buff *skb);
void rust_helper_socket_receive_queue_backlog_insert(struct sock *sk,
						     struct sk_buff *skb);
void rust_helper_socket_receive_queue_backlog_len_add(struct sock *sk,
						      int amount);
int rust_helper_socket_receive_queue_filter_reason(struct sock *sk,
						   struct sk_buff *skb);
int rust_helper_socket_receive_queue_filter_trim(struct sock *sk,
						 struct sk_buff *skb,
						 unsigned int trim_cap);
void rust_helper_socket_receive_queue_bh_lock_nested(struct sock *sk);
void rust_helper_socket_receive_queue_bh_lock(struct sock *sk);
void rust_helper_socket_receive_queue_bh_unlock(struct sock *sk);
bool rust_helper_socket_receive_queue_owned_by_user(const struct sock *sk);
void rust_helper_socket_receive_queue_lockdep_acquire(struct sock *sk);
void rust_helper_socket_receive_queue_lockdep_release(struct sock *sk);
int rust_helper_socket_receive_queue_backlog_rcv(struct sock *sk,
						 struct sk_buff *skb);
void rust_helper_socket_receive_queue_drop(struct sock *sk, struct sk_buff *skb,
					   enum skb_drop_reason reason);
void rust_helper_socket_receive_queue_data_ready(struct sock *sk);
void rust_helper_socket_receive_queue_ref_drop(struct sock *sk);

bool rust_helper_socket_receive_queue_empty_lockless(
	const struct sk_buff_head *list);
void rust_helper_socket_receive_queue_init(struct sk_buff_head *list);
unsigned long
rust_helper_socket_receive_queue_lock_irqsave(struct sk_buff_head *list);
void rust_helper_socket_receive_queue_unlock_irqrestore(
	struct sk_buff_head *list, unsigned long flags);
void rust_helper_socket_receive_queue_splice_init(struct sk_buff_head *list,
						  struct sk_buff_head *keep);
struct sk_buff *
rust_helper_socket_receive_queue_dequeue_private(struct sk_buff_head *list);
void rust_helper_socket_receive_queue_free(struct sk_buff *skb,
					   enum skb_drop_reason reason);
void rust_helper_socket_receive_queue_insert_tail(struct sk_buff_head *list,
						  struct sk_buff *skb);
void rust_helper_socket_receive_queue_insert_head(struct sk_buff_head *list,
						  struct sk_buff *skb);
bool rust_helper_socket_receive_queue_cloned(const struct sk_buff *skb);
bool rust_helper_socket_receive_queue_pp_recycle(const struct sk_buff *skb);
bool rust_helper_socket_receive_queue_frags_readable(const struct sk_buff *skb);
bool rust_helper_socket_receive_queue_zcopy(struct sk_buff *skb);
int rust_helper_socket_receive_queue_tailroom(const struct sk_buff *skb);
unsigned int
rust_helper_socket_receive_queue_headlen(const struct sk_buff *skb);
bool rust_helper_socket_receive_queue_head_locked(const struct sk_buff *skb);
struct skb_shared_info *
rust_helper_socket_receive_queue_shinfo(const struct sk_buff *skb);
unsigned int
rust_helper_socket_receive_queue_end_offset(const struct sk_buff *skb);
int rust_helper_socket_receive_queue_copy_bits(const struct sk_buff *skb,
					       int offset, void *destination,
					       int length);
unsigned char *rust_helper_socket_receive_queue_put(struct sk_buff *skb,
						    int length);
struct page *rust_helper_socket_receive_queue_head_page(const void *head);
unsigned char *
rust_helper_socket_receive_queue_page_address(const struct page *page);
void rust_helper_socket_receive_queue_fill_page_desc(struct sk_buff *skb,
						     int index,
						     struct page *page,
						     int offset, int size);
bool rust_helper_socket_receive_queue_pp_frag_ref(const struct sk_buff *skb);
void rust_helper_socket_receive_queue_frag_ref(struct skb_shared_info *shinfo,
					       int index);
void rust_helper_socket_receive_queue_copy_frags(
	struct skb_shared_info *destination, int index,
	const struct skb_shared_info *source, int count);
void rust_helper_socket_receive_queue_warn_delta(int delta, int length);
int rust_helper_socket_receive_queue_skb_aligned_size(void);
int rust_helper_socket_receive_queue_shinfo_aligned_size(void);

#ifdef CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST

void rust_socket_receive_queue_test_reset(void);
void rust_socket_receive_queue_test_scope(bool isolated);
void rust_socket_receive_queue_test_capture(bool active);
void rust_socket_receive_queue_test_fail_next(u32 entry, u32 stage);
u32 rust_socket_receive_queue_test_failure_count(void);
u32 rust_socket_receive_queue_test_count(u32 entry, u32 stage);
u32 rust_socket_receive_queue_test_trace_count(void);
u32 rust_socket_receive_queue_test_trace_at(u32 index);

#endif /* CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_SOCKET_RECEIVE_QUEUE_STATE */

#endif /* _LINUX_SOCKET_RECEIVE_QUEUE_STATE_RUST_H */
