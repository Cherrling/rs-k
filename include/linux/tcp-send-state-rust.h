/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Helpers for native Rust TCP send state.
 */

#ifndef _LINUX_TCP_SEND_STATE_RUST_H
#define _LINUX_TCP_SEND_STATE_RUST_H

#include <linux/net.h>
#include <linux/skbuff.h>
#include <linux/types.h>
#include <net/sock.h>
#include <net/tcp.h>

struct net_devmem_dmabuf_binding;

#define RUST_TCP_SEND_DATA_WAIT 0
#define RUST_TCP_SEND_DATA_NEW_SEGMENT 1
#define RUST_TCP_SEND_DATA_PROGRESS 2

#define RUST_TCP_SEND_STAGE_COUNT 86

#define RUST_TCP_SEND_STAGE_ENTRY 0
#define RUST_TCP_SEND_STAGE_LOCK 1
#define RUST_TCP_SEND_STAGE_LOCKED 2
#define RUST_TCP_SEND_STAGE_UNLOCK 3
#define RUST_TCP_SEND_STAGE_SPLICE_ENTRY 4
#define RUST_TCP_SEND_STAGE_SPLICE_TAIL 5
#define RUST_TCP_SEND_STAGE_SPLICE_LOCK 6
#define RUST_TCP_SEND_STAGE_SPLICE_MSS 7
#define RUST_TCP_SEND_STAGE_SPLICE_PUSH 8
#define RUST_TCP_SEND_STAGE_FAST_ENTRY 9
#define RUST_TCP_SEND_STAGE_FAST_FEATURE 10
#define RUST_TCP_SEND_STAGE_FAST_EXISTING 11
#define RUST_TCP_SEND_STAGE_FAST_ALLOC 12
#define RUST_TCP_SEND_STAGE_FAST_INSTALL 13
#define RUST_TCP_SEND_STAGE_FAST_CONNECT 14
#define RUST_TCP_SEND_STAGE_FAST_STREAM_CONNECT 15
#define RUST_TCP_SEND_STAGE_FAST_COMPLETE 16
#define RUST_TCP_SEND_STAGE_RATE_ENTRY 17
#define RUST_TCP_SEND_STAGE_RATE_WINDOW 18
#define RUST_TCP_SEND_STAGE_RATE_SET 19
#define RUST_TCP_SEND_STAGE_LOCKED_ENTRY 20
#define RUST_TCP_SEND_STAGE_COOKIE_INIT 21
#define RUST_TCP_SEND_STAGE_COOKIE_PARSE 22
#define RUST_TCP_SEND_STAGE_ZCOPY_MODE 23
#define RUST_TCP_SEND_STAGE_ZCOPY_REALLOC 24
#define RUST_TCP_SEND_STAGE_ZCOPY_BINDING 25
#define RUST_TCP_SEND_STAGE_ZCOPY_VALIDATE 26
#define RUST_TCP_SEND_STAGE_FAST_PATH 27
#define RUST_TCP_SEND_STAGE_SOCKET_TIMEOUT 28
#define RUST_TCP_SEND_STAGE_RATE_CHECK 29
#define RUST_TCP_SEND_STAGE_WAIT_CONNECT 30
#define RUST_TCP_SEND_STAGE_REPAIR 31
#define RUST_TCP_SEND_STAGE_REPAIR_RECEIVE 32
#define RUST_TCP_SEND_STAGE_REPAIR_VALIDATE 33
#define RUST_TCP_SEND_STAGE_COOKIE_ERROR 34
#define RUST_TCP_SEND_STAGE_CLEAR_ASYNC 35
#define RUST_TCP_SEND_STAGE_RESTART 36
#define RUST_TCP_SEND_STAGE_MSS 37
#define RUST_TCP_SEND_STAGE_SOCKET_ERROR 38
#define RUST_TCP_SEND_STAGE_DATA_LOOP 39
#define RUST_TCP_SEND_STAGE_QUEUE_TAIL 40
#define RUST_TCP_SEND_STAGE_TRACE 41
#define RUST_TCP_SEND_STAGE_NEW_SEGMENT 42
#define RUST_TCP_SEND_STAGE_MEMORY_FREE 43
#define RUST_TCP_SEND_STAGE_BACKLOG_FLUSH 44
#define RUST_TCP_SEND_STAGE_ALLOCATE 45
#define RUST_TCP_SEND_STAGE_ENTAIL 46
#define RUST_TCP_SEND_STAGE_DATA_LEFT 47
#define RUST_TCP_SEND_STAGE_COPY_PATH 48
#define RUST_TCP_SEND_STAGE_COPY_REFILL 49
#define RUST_TCP_SEND_STAGE_COPY_FRAG 50
#define RUST_TCP_SEND_STAGE_COPY_DOWNGRADE 51
#define RUST_TCP_SEND_STAGE_COPY_WMEM 52
#define RUST_TCP_SEND_STAGE_COPY_DATA 53
#define RUST_TCP_SEND_STAGE_COPY_COMPLETE 54
#define RUST_TCP_SEND_STAGE_ZCOPY_PATH 55
#define RUST_TCP_SEND_STAGE_ZCOPY_PURE 56
#define RUST_TCP_SEND_STAGE_ZCOPY_WMEM 57
#define RUST_TCP_SEND_STAGE_ZCOPY_DATA 58
#define RUST_TCP_SEND_STAGE_ZCOPY_COMPLETE 59
#define RUST_TCP_SEND_STAGE_SPLICE_PATH 60
#define RUST_TCP_SEND_STAGE_SPLICE_DOWNGRADE 61
#define RUST_TCP_SEND_STAGE_SPLICE_WMEM 62
#define RUST_TCP_SEND_STAGE_SPLICE_DATA 63
#define RUST_TCP_SEND_STAGE_SPLICE_COMPLETE 64
#define RUST_TCP_SEND_STAGE_COMMIT 65
#define RUST_TCP_SEND_STAGE_COMMIT_EOR 66
#define RUST_TCP_SEND_STAGE_CONTINUE 67
#define RUST_TCP_SEND_STAGE_FORCE_PUSH 68
#define RUST_TCP_SEND_STAGE_PUSH_ONE 69
#define RUST_TCP_SEND_STAGE_WAIT_SPACE 70
#define RUST_TCP_SEND_STAGE_WAIT_NOSPACE 71
#define RUST_TCP_SEND_STAGE_WAIT_REMOVE_EMPTY 72
#define RUST_TCP_SEND_STAGE_WAIT_PUSH 73
#define RUST_TCP_SEND_STAGE_WAIT_MEMORY 74
#define RUST_TCP_SEND_STAGE_OUT_PUSH 75
#define RUST_TCP_SEND_STAGE_TIMESTAMP 76
#define RUST_TCP_SEND_STAGE_UARG_PUT 77
#define RUST_TCP_SEND_STAGE_BINDING_PUT 78
#define RUST_TCP_SEND_STAGE_DONE 79
#define RUST_TCP_SEND_STAGE_ERROR_REMOVE 80
#define RUST_TCP_SEND_STAGE_ERROR_RETRY 81
#define RUST_TCP_SEND_STAGE_ERROR_ABORT 82
#define RUST_TCP_SEND_STAGE_ERROR_RETURN 83
#define RUST_TCP_SEND_STAGE_ERROR_WAKE 84
#define RUST_TCP_SEND_STAGE_PARTIAL 85

#ifdef CONFIG_RUST_TCP_SEND_STATE

void rust_helper_tcp_send_lock(struct sock *sk);
void rust_helper_tcp_send_unlock(struct sock *sk);
bool rust_helper_tcp_send_splice_tail(const struct sock *sk);
int rust_helper_tcp_send_nonagle(const struct sock *sk);

int rust_helper_tcp_send_fastopen_check(struct sock *sk,
					const struct msghdr *msg);
int rust_helper_tcp_send_fastopen_alloc(struct sock *sk, struct msghdr *msg,
					size_t size, struct ubuf_info *uarg);
int rust_helper_tcp_send_fastopen_connect(struct sock *sk);
int rust_helper_tcp_send_fastopen_stream(struct sock *sk,
					 const struct msghdr *msg);
bool rust_helper_tcp_send_fastopen_complete(struct sock *sk, int *copied);

bool rust_helper_tcp_send_mark_app_limited(struct sock *sk);

const struct ubuf_info *rust_helper_tcp_send_msg_ubuf(const struct msghdr *msg);
size_t rust_helper_tcp_send_msg_controllen(const struct msghdr *msg);
size_t rust_helper_tcp_send_msg_namelen(const struct msghdr *msg);
bool rust_helper_tcp_send_sock_zerocopy(const struct sock *sk);
bool rust_helper_tcp_send_route_sg(const struct sock *sk);
bool rust_helper_tcp_send_defer_connect(const struct sock *sk);
bool rust_helper_tcp_send_repair(const struct sock *sk);
int rust_helper_tcp_send_repair_queue(const struct sock *sk);
int rust_helper_tcp_send_repair_receive(struct sock *sk, struct msghdr *msg,
					size_t size);
void rust_helper_tcp_send_cookie_init(const struct sock *sk,
				      struct sockcm_cookie *sockc);
int rust_helper_tcp_send_cookie_parse(struct sock *sk, struct msghdr *msg,
				      struct sockcm_cookie *sockc);

struct ubuf_info *rust_helper_tcp_send_skb_zcopy(struct sk_buff *skb);
struct ubuf_info *rust_helper_tcp_send_zcopy_realloc(struct sock *sk,
						     size_t size,
						     struct ubuf_info *uarg,
						     bool devmem);
void rust_helper_tcp_send_zcopy_disable(struct ubuf_info *uarg);
struct net_devmem_dmabuf_binding *
rust_helper_tcp_send_get_binding(struct sock *sk, unsigned int id);
/* clang-format off */
int rust_helper_tcp_send_binding_error(const struct net_devmem_dmabuf_binding *binding);
/* clang-format on */
void rust_helper_tcp_send_binding_put(struct net_devmem_dmabuf_binding *binding);
bool rust_helper_tcp_send_uarg_owned(struct msghdr *msg,
				     const struct ubuf_info *uarg);
void rust_helper_tcp_send_uarg_put(struct ubuf_info *uarg);
void rust_helper_tcp_send_uarg_abort(struct ubuf_info *uarg);

long rust_helper_tcp_send_sndtimeo(const struct sock *sk, bool nonblock);
int rust_helper_tcp_send_wait_connect(struct sock *sk, long *timeo);
bool rust_helper_tcp_send_passive_fastopen(const struct sock *sk);
int rust_helper_tcp_send_state(const struct sock *sk);
void rust_helper_tcp_send_clear_async_nospace(struct sock *sk);
bool rust_helper_tcp_send_socket_error(const struct sock *sk);
bool rust_helper_tcp_send_shutdown(const struct sock *sk);

struct sk_buff *rust_helper_tcp_send_write_tail(const struct sock *sk);
unsigned int rust_helper_tcp_send_skb_len(const struct sk_buff *skb);
void rust_helper_tcp_send_trace(struct sock *sk, const struct msghdr *msg,
				const struct sk_buff *skb, int size_goal);
bool rust_helper_tcp_send_can_collapse(const struct sock *sk,
				       const struct sk_buff *skb);
bool rust_helper_tcp_send_frags_compatible(const struct sk_buff *skb,
					   bool binding);
bool rust_helper_tcp_send_stream_memory_free(const struct sock *sk);
bool rust_helper_tcp_send_flush_backlog(struct sock *sk);
bool rust_helper_tcp_send_queues_empty(const struct sock *sk);
struct sk_buff *rust_helper_tcp_send_alloc_skb(struct sock *sk,
					       bool force_schedule);
void rust_helper_tcp_send_set_decrypted(struct sk_buff *skb,
					unsigned int flags);
void rust_helper_tcp_send_entail(struct sock *sk, struct sk_buff *skb);
void rust_helper_tcp_send_mark_repaired(struct sock *sk, struct sk_buff *skb);
size_t rust_helper_tcp_send_data_left(const struct msghdr *msg);
int rust_helper_tcp_send_copy_data(struct sock *sk, struct msghdr *msg,
				   struct sk_buff *skb, int size_goal,
				   int *copy);
/* clang-format off */
int rust_helper_tcp_send_zerocopy_data(struct sock *sk, struct msghdr *msg,
				       struct sk_buff *skb, int size_goal,
				       struct ubuf_info *uarg,
				       struct net_devmem_dmabuf_binding *binding,
				       int *copy);
/* clang-format on */
int rust_helper_tcp_send_splice_data(struct sock *sk, struct msghdr *msg,
				     struct sk_buff *skb, int size_goal,
				     unsigned int flags, int *copy);
void rust_helper_tcp_send_commit(struct sock *sk, struct sk_buff *skb, int copy,
				 int copied);
void rust_helper_tcp_send_mark_eor(struct sk_buff *skb);
bool rust_helper_tcp_send_can_continue(struct sock *sk,
				       const struct sk_buff *skb, int size_goal,
				       int flags);
void rust_helper_tcp_send_set_nospace(struct sock *sk);
int rust_helper_tcp_send_wait_memory(struct sock *sk, long *timeo);
void rust_helper_tcp_send_timestamp(struct sock *sk,
				    struct sockcm_cookie *sockc);
void rust_helper_tcp_send_error_wake(struct sock *sk);

#ifdef CONFIG_TCP_SEND_STATE_KUNIT_TEST
void rust_tcp_send_test_reset(void);
void rust_tcp_send_test_fail_next(unsigned int stage);
int rust_tcp_send_test_count(unsigned int stage);
int rust_tcp_send_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_TCP_SEND_STATE */

#endif /* _LINUX_TCP_SEND_STATE_RUST_H */
