/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Helpers for native Rust socket listen and accept state.
 */

#ifndef _LINUX_SOCKET_LISTEN_ACCEPT_RUST_H
#define _LINUX_SOCKET_LISTEN_ACCEPT_RUST_H

#include <linux/net.h>
#include <linux/skbuff.h>
#include <linux/types.h>
#include <net/inet_connection_sock.h>
#include <net/request_sock.h>
#include <net/sock.h>
#include <net/tcp.h>

#ifdef CONFIG_RUST_SOCKET_LISTEN_ACCEPT

#define RUST_LISTEN_ACCEPT_TEST_GENERIC_LISTEN_ENTRY 0
#define RUST_LISTEN_ACCEPT_TEST_GENERIC_LISTEN_SECURITY 1
#define RUST_LISTEN_ACCEPT_TEST_GENERIC_LISTEN_OPS 2
#define RUST_LISTEN_ACCEPT_TEST_KERNEL_LISTEN_OPS 3
#define RUST_LISTEN_ACCEPT_TEST_KERNEL_ACCEPT_ALLOCATE 4
#define RUST_LISTEN_ACCEPT_TEST_KERNEL_ACCEPT_OPS 5
#define RUST_LISTEN_ACCEPT_TEST_INET_LISTEN_ENTRY 6
#define RUST_LISTEN_ACCEPT_TEST_INET_LISTEN_STATE 7
#define RUST_LISTEN_ACCEPT_TEST_INET_LISTEN_CORE 8
#define RUST_LISTEN_ACCEPT_TEST_INET_LISTEN_BACKLOG 9
#define RUST_LISTEN_ACCEPT_TEST_INET_LISTEN_FASTOPEN 10
#define RUST_LISTEN_ACCEPT_TEST_INET_LISTEN_START 11
#define RUST_LISTEN_ACCEPT_TEST_INET_LISTEN_BPF 12
#define RUST_LISTEN_ACCEPT_TEST_LISTEN_START_ULP 13
#define RUST_LISTEN_ACCEPT_TEST_LISTEN_START_QUEUE 14
#define RUST_LISTEN_ACCEPT_TEST_LISTEN_START_DELACK 15
#define RUST_LISTEN_ACCEPT_TEST_LISTEN_START_STATE 16
#define RUST_LISTEN_ACCEPT_TEST_LISTEN_START_PORT 17
#define RUST_LISTEN_ACCEPT_TEST_LISTEN_START_HASH 18
#define RUST_LISTEN_ACCEPT_TEST_ACCEPT_ENTRY 19
#define RUST_LISTEN_ACCEPT_TEST_ACCEPT_STATE 20
#define RUST_LISTEN_ACCEPT_TEST_ACCEPT_WAIT 21
#define RUST_LISTEN_ACCEPT_TEST_ACCEPT_DEQUEUE 22
#define RUST_LISTEN_ACCEPT_TEST_ACCEPT_TFO 23
#define RUST_LISTEN_ACCEPT_TEST_ACCEPT_RELEASE 24
#define RUST_LISTEN_ACCEPT_TEST_INET_ACCEPT_ENTRY 25
#define RUST_LISTEN_ACCEPT_TEST_INET_ACCEPT_PROTOCOL 26
#define RUST_LISTEN_ACCEPT_TEST_INET_ACCEPT_CHILD_LOCK 27
#define RUST_LISTEN_ACCEPT_TEST_INET_ACCEPT_MEMCG 28
#define RUST_LISTEN_ACCEPT_TEST_INET_ACCEPT_STATE 29
#define RUST_LISTEN_ACCEPT_TEST_INET_ACCEPT_GRAFT 30
#define RUST_LISTEN_ACCEPT_TEST_QUEUE_ADD_ENTRY 31
#define RUST_LISTEN_ACCEPT_TEST_QUEUE_ADD_LISTENER 32
#define RUST_LISTEN_ACCEPT_TEST_LISTEN_STOP_ENTRY 33
#define RUST_LISTEN_ACCEPT_TEST_LISTEN_STOP_LOOP 34
#define RUST_LISTEN_ACCEPT_TEST_LISTEN_STOP_MIGRATE 35
#define RUST_LISTEN_ACCEPT_TEST_LISTEN_STOP_FASTOPEN 36
#define RUST_LISTEN_ACCEPT_TEST_REQUEST_ADMISSION_ENTRY 37
#define RUST_LISTEN_ACCEPT_TEST_REQUEST_ADMISSION_SYNCCOOKIES 38
#define RUST_LISTEN_ACCEPT_TEST_REQUEST_ADMISSION_QUEUE 39
#define RUST_LISTEN_ACCEPT_TEST_REQUEST_ADMISSION_ACCEPTQ 40
#define RUST_LISTEN_ACCEPT_TEST_SYNCCOOKIE_ENTRY 41
#define RUST_LISTEN_ACCEPT_TEST_SYNCCOOKIE_FLOOD 42
#define RUST_LISTEN_ACCEPT_TEST_SYNCCOOKIE_ACCEPTQ 43
#define RUST_LISTEN_ACCEPT_TEST_STAGE_COUNT 44

/*
 * Generic listen and accept primitives.
 */
int rust_helper_listen_somaxconn(struct socket *sock);
int rust_helper_listen_security(struct socket *sock, int backlog);
int rust_helper_listen_ops(struct socket *sock, int backlog);
void rust_helper_listen_socket_identity(const struct sock *sk, int *family,
					int *type, int *protocol);
int rust_helper_accept_security(struct socket *sock, struct socket *newsock);
int rust_helper_accept_ops(struct socket *sock, struct socket *newsock,
			   struct proto_accept_arg *arg);
void rust_helper_accept_finish(struct socket *sock, struct socket *newsock);

/*
 * IPv4 listener primitives.
 */
u8 rust_helper_listen_sk_state(const struct sock *sk);
int rust_helper_listen_ulp_check(const struct sock *sk);
void rust_helper_listen_accept_queue_alloc(struct sock *sk);
void rust_helper_listen_ack_backlog_reset(struct sock *sk);
void rust_helper_listen_delack_init(struct sock *sk);
void rust_helper_listen_state_store(struct sock *sk, u8 state);
int rust_helper_listen_get_port(struct sock *sk);
void rust_helper_listen_set_sport(struct sock *sk);
void rust_helper_listen_reset_dst(struct sock *sk);
int rust_helper_listen_hash(struct sock *sk);
void rust_helper_listen_state_set(struct sock *sk, u8 state);
void rust_helper_listen_set_max_backlog(struct sock *sk, int backlog);
int rust_helper_listen_fastopen_policy(struct sock *sk);
bool rust_helper_listen_fastopen_queue_set(struct sock *sk);
void rust_helper_listen_fastopen_tune(struct sock *sk, int backlog);
void rust_helper_listen_fastopen_key_init(struct sock *sk);
void rust_helper_listen_call_bpf(struct sock *sk);

/*
 * Accept queue, TFO, and child publication primitives.
 */
bool rust_helper_accept_memcg_enabled(void);
void rust_helper_accept_memcg_charge(struct sock *sk);
void rust_helper_accept_rps_record(struct sock *sk);
void rust_helper_accept_assert_state(const struct sock *sk);
void rust_helper_accept_copy_zc(struct socket *parent, struct socket *child);
void rust_helper_accept_graft(struct sock *sk, struct socket *sock);
struct sock *rust_helper_accept_protocol(struct sock *sk,
					 struct proto_accept_arg *arg);
void rust_helper_accept_lock_child(struct sock *sk);
void rust_helper_accept_unlock_child(struct sock *sk);
void rust_helper_accept_child_abort(struct sock *sk);
bool rust_helper_accept_queue_empty(struct sock *sk);
struct request_sock *rust_helper_accept_queue_remove(struct sock *sk);
struct sock *rust_helper_accept_request_child(const struct request_sock *req);
void rust_helper_accept_request_clear_child(struct request_sock *req);
bool rust_helper_accept_request_tfo_listener(const struct request_sock *req);
long rust_helper_accept_rcvtimeo(struct sock *sk, bool nonblock);
int rust_helper_accept_wait(struct sock *sk, long timeo);
int rust_helper_accept_socket_protocol(const struct sock *sk);
void rust_helper_accept_fastopen_lock(struct sock *sk);
void rust_helper_accept_fastopen_unlock(struct sock *sk);
void rust_helper_accept_reqsk_put(struct request_sock *req);
void rust_helper_accept_init_child_locks(struct sock *sk);

/*
 * Listener close and request queue primitives.
 */
void rust_helper_listen_accept_queue_lock(struct sock *sk);
void rust_helper_listen_accept_queue_unlock(struct sock *sk);
void rust_helper_listen_accept_queue_append(struct sock *sk,
					    struct request_sock *req,
					    struct sock *child);
void rust_helper_listen_child_forget(struct sock *sk, struct request_sock *req,
				     struct sock *child);
void rust_helper_listen_bh_disable(void);
void rust_helper_listen_bh_enable(void);
void rust_helper_listen_child_lock(struct sock *sk);
void rust_helper_listen_child_unlock(struct sock *sk);
void rust_helper_listen_child_hold(struct sock *sk);
void rust_helper_listen_child_put(struct sock *sk);
void rust_helper_listen_child_assert_unowned(struct sock *sk);
struct sock *rust_helper_listen_reuseport_migrate(struct sock *listener,
						  struct sock *child);
struct request_sock *rust_helper_listen_reqsk_clone(struct request_sock *req,
						    struct sock *sk);
void rust_helper_listen_reqsk_ref_init(struct request_sock *req);
void rust_helper_listen_reqsk_migrate_reset(struct request_sock *req);
void rust_helper_listen_rcu_lock(void);
void rust_helper_listen_rcu_unlock(void);
void rust_helper_listen_stats_migrate_success(struct sock *sk);
void rust_helper_listen_stats_migrate_failure(struct sock *sk);
void rust_helper_listen_data_ready(struct sock *sk);
bool rust_helper_listen_has_bpf_ctx(void);
void rust_helper_listen_cond_resched(void);
struct request_sock *rust_helper_listen_fastopen_rst_detach(struct sock *sk);
struct request_sock *rust_helper_listen_reqsk_next(struct request_sock *req);
void rust_helper_listen_warn_backlog(struct sock *sk);

/*
 * TCP request admission and syncookie primitives.
 */
u32 rust_helper_tcp_request_isn(const struct sk_buff *skb);
u8 rust_helper_tcp_request_syncookies(struct sock *sk);
bool rust_helper_tcp_request_queue_full(struct sock *sk);
bool rust_helper_tcp_request_acceptq_full(struct sock *sk);
bool rust_helper_tcp_request_syn_flood(struct sock *sk, const char *slab_name);
void rust_helper_tcp_request_overflow(struct sock *sk);
u16 rust_helper_tcp_request_parse_mss(const struct tcphdr *th,
				      unsigned int user_mss);
unsigned int rust_helper_tcp_request_user_mss(const struct sock *sk);
u16 rust_helper_tcp_request_mss_clamp(const struct tcp_request_sock_ops *ops);
const char *
rust_helper_tcp_request_slab_name(const struct request_sock_ops *ops);

int tcp_conn_request_admission(struct sock *sk, struct sk_buff *skb,
			       const char *slab_name, bool *want_cookie,
			       u32 *isn, u8 *syncookies);
u16 tcp_get_syncookie_mss(struct request_sock_ops *rsk_ops,
			  const struct tcp_request_sock_ops *af_ops,
			  struct sock *sk, struct tcphdr *th);

#ifdef CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST
void rust_listen_accept_test_reset(void);
void rust_listen_accept_test_fail_next(unsigned int stage);
int rust_listen_accept_test_count(unsigned int stage);
int rust_listen_accept_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_SOCKET_LISTEN_ACCEPT */

#endif /* _LINUX_SOCKET_LISTEN_ACCEPT_RUST_H */
