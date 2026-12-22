/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SOCKET_ERROR_STATE_RUST_H
#define _LINUX_SOCKET_ERROR_STATE_RUST_H

#include <linux/errqueue.h>
#include <linux/skbuff.h>
#include <linux/socket.h>
#include <linux/types.h>
#include <net/sock.h>

#define RUST_SOCKET_ERROR_TEST_STAGE_ENTRY 0
#define RUST_SOCKET_ERROR_TEST_STAGE_PROGRESS 1
#define RUST_SOCKET_ERROR_TEST_STAGE_ROLLBACK 2
#define RUST_SOCKET_ERROR_TEST_STAGE_COMPLETE 3
#define RUST_SOCKET_ERROR_TEST_STAGE_COUNT 4

#define RUST_SOCKET_ERROR_TEST_ENTRY_COLLECT 1
#define RUST_SOCKET_ERROR_TEST_ENTRY_REPORT 2
#define RUST_SOCKET_ERROR_TEST_ENTRY_QUEUE 3
#define RUST_SOCKET_ERROR_TEST_ENTRY_DEQUEUE 4
#define RUST_SOCKET_ERROR_TEST_ENTRY_RECV 5
#define RUST_SOCKET_ERROR_TEST_ENTRY_COUNT 5

#define RUST_SOCKET_ERROR_TEST_TRACE_ACTIVE_READ 1
#define RUST_SOCKET_ERROR_TEST_TRACE_ACTIVE_EXCHANGE 2
#define RUST_SOCKET_ERROR_TEST_TRACE_REPORT_CALLBACK 3
#define RUST_SOCKET_ERROR_TEST_TRACE_REPORT_FAMILY 4
#define RUST_SOCKET_ERROR_TEST_TRACE_REPORT_TRACE 5
#define RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_RMEM 6
#define RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_RCVBUF 7
#define RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_CAPACITY 8
#define RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_ORPHAN 9
#define RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_SET_SK 10
#define RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_SET_DESTRUCTOR 11
#define RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_ACCOUNT 12
#define RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_MARK 13
#define RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_FORCE_DST 14
#define RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_TAIL 15
#define RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_DEAD 16
#define RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_REPORT 17
#define RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_EMPTY 18
#define RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_LOCK 19
#define RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_POP 20
#define RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_PEEK 21
#define RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_NEXT_ORIGIN 22
#define RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_SET_ERROR 23
#define RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_UNLOCK 24
#define RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_CURRENT_ORIGIN 25
#define RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_CLEAR 26
#define RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_REPORT 27
#define RUST_SOCKET_ERROR_TEST_TRACE_RECV_DEQUEUE 28
#define RUST_SOCKET_ERROR_TEST_TRACE_RECV_EMPTY 29
#define RUST_SOCKET_ERROR_TEST_TRACE_RECV_LENGTH 30
#define RUST_SOCKET_ERROR_TEST_TRACE_RECV_TRUNCATE 31
#define RUST_SOCKET_ERROR_TEST_TRACE_RECV_COPY 32
#define RUST_SOCKET_ERROR_TEST_TRACE_RECV_COPY_ERROR 33
#define RUST_SOCKET_ERROR_TEST_TRACE_RECV_TIMESTAMP 34
#define RUST_SOCKET_ERROR_TEST_TRACE_RECV_EXTENDED 35
#define RUST_SOCKET_ERROR_TEST_TRACE_RECV_CMSG 36
#define RUST_SOCKET_ERROR_TEST_TRACE_RECV_FLAGS 37
#define RUST_SOCKET_ERROR_TEST_TRACE_RECV_FREE 38

int sock_error(struct sock *sk);
void sk_error_report(struct sock *sk);
int sock_queue_err_skb(struct sock *sk, struct sk_buff *skb);
struct sk_buff *sock_dequeue_err_skb(struct sock *sk);
int sock_recv_errqueue(struct sock *sk, struct msghdr *msg, int len, int level,
		       int type);

#ifdef CONFIG_RUST_SOCKET_ERROR_STATE

int rust_helper_socket_error_read_active(const struct sock *sk);
int rust_helper_socket_error_exchange_active(struct sock *sk, int value);
void rust_helper_socket_error_set_active(struct sock *sk, int value);
u16 rust_helper_socket_error_read_family(const struct sock *sk);
void rust_helper_socket_error_report_callback(struct sock *sk);
void rust_helper_socket_error_trace_inet_report(struct sock *sk);
u32 rust_helper_socket_error_rmem_alloc(const struct sock *sk);
u32 rust_helper_socket_error_rcvbuf(const struct sock *sk);
void rust_helper_socket_error_rmem_add(struct sock *sk, unsigned int amount);
bool rust_helper_socket_error_is_dead(const struct sock *sk);

bool rust_helper_socket_error_queue_empty_lockless(
	const struct sk_buff_head *list);
unsigned long
rust_helper_socket_error_queue_lock_irqsave(struct sk_buff_head *list);
void rust_helper_socket_error_queue_unlock_irqrestore(struct sk_buff_head *list,
						      unsigned long flags);
struct sk_buff *
rust_helper_socket_error_queue_dequeue(struct sk_buff_head *list);
struct sk_buff *
rust_helper_socket_error_queue_peek(const struct sk_buff_head *list);
void rust_helper_socket_error_skb_orphan(struct sk_buff *skb);
void rust_helper_socket_error_skb_set_sk(struct sk_buff *skb, struct sock *sk);
void rust_helper_socket_error_skb_set_rmem_destructor(struct sk_buff *skb);
void rust_helper_socket_error_skb_mark_outgoing(struct sk_buff *skb);
void rust_helper_socket_error_skb_force_dst(struct sk_buff *skb);
u8 rust_helper_socket_error_skb_origin(const struct sk_buff *skb);
u32 rust_helper_socket_error_skb_errno(const struct sk_buff *skb);
int rust_helper_socket_error_skb_copy_msg(const struct sk_buff *skb,
					  struct msghdr *msg, int copied);
void rust_helper_socket_error_skb_recv_timestamp(struct msghdr *msg,
						 struct sock *sk,
						 struct sk_buff *skb);
void rust_helper_socket_error_skb_copy_extended(
	const struct sk_buff *skb, struct sock_extended_err *destination);
void rust_helper_socket_error_skb_free(struct sk_buff *skb);

#ifdef CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST

void rust_socket_error_test_reset(void);
void rust_socket_error_test_scope(bool isolated);
void rust_socket_error_test_capture(bool active);
void rust_socket_error_test_fail_next(u32 entry, u32 stage);
u32 rust_socket_error_test_failure_count(void);
u32 rust_socket_error_test_count(u32 entry, u32 stage);
u32 rust_socket_error_test_trace_count(void);
u32 rust_socket_error_test_trace_at(u32 index);

#endif /* CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_SOCKET_ERROR_STATE */

#endif /* _LINUX_SOCKET_ERROR_STATE_RUST_H */
