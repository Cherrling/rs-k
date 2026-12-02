/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Helpers for native Rust socket bind and connect state.
 */

#ifndef _LINUX_SOCKET_BIND_CONNECT_RUST_H
#define _LINUX_SOCKET_BIND_CONNECT_RUST_H

#include <linux/net.h>
#include <linux/socket.h>
#include <linux/types.h>
#include <net/inet_common.h>
#include <net/sock.h>

#ifdef CONFIG_RUST_SOCKET_BIND_CONNECT

#define RUST_BIND_FORCE_ADDRESS_NO_PORT BIND_FORCE_ADDRESS_NO_PORT
#define RUST_BIND_WITH_LOCK BIND_WITH_LOCK
#define RUST_BIND_FROM_BPF BIND_FROM_BPF
#define RUST_BIND_NO_CAP_NET_BIND_SERVICE BIND_NO_CAP_NET_BIND_SERVICE

#define RUST_BIND_TEST_GENERIC_BIND_ENTRY 0
#define RUST_BIND_TEST_GENERIC_BIND_SECURITY 1
#define RUST_BIND_TEST_GENERIC_BIND_OPS 2
#define RUST_BIND_TEST_GENERIC_CONNECT_ENTRY 3
#define RUST_BIND_TEST_GENERIC_CONNECT_SECURITY 4
#define RUST_BIND_TEST_GENERIC_CONNECT_OPS 5
#define RUST_BIND_TEST_INET_BIND_ENTRY 6
#define RUST_BIND_TEST_INET_BIND_PROTO 7
#define RUST_BIND_TEST_INET_BIND_LENGTH 8
#define RUST_BIND_TEST_INET_BIND_BPF 9
#define RUST_BIND_TEST_INET_BIND_CORE 10
#define RUST_BIND_TEST_INET_BIND_FAMILY 11
#define RUST_BIND_TEST_INET_BIND_ROUTE 12
#define RUST_BIND_TEST_INET_BIND_ADDRESS 13
#define RUST_BIND_TEST_INET_BIND_CAPABILITY 14
#define RUST_BIND_TEST_INET_BIND_LOCK 15
#define RUST_BIND_TEST_INET_BIND_STATE 16
#define RUST_BIND_TEST_INET_BIND_PORT 17
#define RUST_BIND_TEST_INET_BIND_POST 18
#define RUST_BIND_TEST_INET_BIND_PUBLISH 19
#define RUST_BIND_TEST_INET_BIND_UNLOCK 20
#define RUST_BIND_TEST_INET_DGRAM_ENTRY 21
#define RUST_BIND_TEST_INET_DGRAM_LENGTH 22
#define RUST_BIND_TEST_INET_DGRAM_DISCONNECT 23
#define RUST_BIND_TEST_INET_DGRAM_PRECONNECT 24
#define RUST_BIND_TEST_INET_DGRAM_AUTOBIND 25
#define RUST_BIND_TEST_INET_DGRAM_CONNECT 26
#define RUST_BIND_TEST_INET_STREAM_ENTRY 27
#define RUST_BIND_TEST_INET_STREAM_LENGTH 28
#define RUST_BIND_TEST_INET_STREAM_DISCONNECT 29
#define RUST_BIND_TEST_INET_STREAM_STATE 30
#define RUST_BIND_TEST_INET_STREAM_PRECONNECT 31
#define RUST_BIND_TEST_INET_STREAM_CONNECT 32
#define RUST_BIND_TEST_INET_STREAM_WAIT 33
#define RUST_BIND_TEST_INET_STREAM_SIGNAL 34
#define RUST_BIND_TEST_INET_STREAM_DISCONNECTS 35
#define RUST_BIND_TEST_INET_STREAM_CLOSED 36
#define RUST_BIND_TEST_INET_STREAM_ERROR 37
#define RUST_BIND_TEST_INET_STREAM_UNLOCK 38
#define RUST_BIND_TEST_STAGE_COUNT 39

/*
 * Generic socket address and callback primitives.
 */
void rust_helper_socket_copy_addr(struct __kernel_sockaddr_storage *address,
				  const struct sockaddr_unsized *source,
				  int addrlen);
int rust_helper_socket_bind_security(struct socket *sock,
				     struct __kernel_sockaddr_storage *address,
				     int addrlen);
int rust_helper_socket_bind_ops(struct socket *sock,
				struct __kernel_sockaddr_storage *address,
				int addrlen);
int rust_helper_socket_connect_sec(struct socket *sock,
				   struct __kernel_sockaddr_storage *address,
				   int addrlen);
int rust_helper_socket_connect_ops(struct socket *sock,
				   struct __kernel_sockaddr_storage *address,
				   int addrlen, int flags);

/*
 * IPv4 bind primitives.
 */
const struct proto *rust_helper_inet_proto_read(struct sock *sk);
u8 rust_helper_inet_sk_state(const struct sock *sk);
u16 rust_helper_inet_num(const struct sock *sk);
u32 rust_helper_inet_fib_table(struct sock *sk);
unsigned int rust_helper_inet_addr_type(struct sock *sk, __be32 address);
bool rust_helper_inet_addr_valid_or_nonlocal(struct sock *sk, __be32 address,
					     unsigned int address_type);
bool rust_helper_inet_port_needs_bind_service(struct sock *sk,
					      unsigned short port);
bool rust_helper_inet_ns_capable(struct sock *sk);
int rust_helper_inet_bind_bpf(struct sock *sk, struct sockaddr_unsized *address,
			      int *addrlen, u32 *flags);
int rust_helper_inet_post_bind_bpf(struct sock *sk);
void rust_helper_inet_lock_sock(struct sock *sk);
void rust_helper_inet_release_sock(struct sock *sk);
bool rust_helper_inet_bind_address_no_port(struct sock *sk);
void rust_helper_inet_set_bind_addr(struct sock *sk, __be32 address,
				    bool use_device);
void rust_helper_inet_clear_bind_addr(struct sock *sk);
void rust_helper_inet_finish_bind(struct sock *sk, unsigned short port);
int rust_helper_inet_proto_get_port(const struct proto *prot, struct sock *sk,
				    unsigned short port);
void rust_helper_inet_proto_put_port(const struct proto *prot, struct sock *sk);

/*
 * IPv4 connect primitives.
 */
bool rust_helper_inet_pre_connect_enabled(struct sock *sk);
bool rust_helper_inet_defer_connect(struct sock *sk);
int rust_helper_inet_autobind(struct sock *sk);
int rust_helper_inet_proto_disconnect(const struct proto *prot, struct sock *sk,
				      int flags);
int rust_helper_inet_proto_pre_connect(const struct proto *prot,
				       struct sock *sk,
				       struct sockaddr_unsized *address,
				       int addrlen);
int rust_helper_inet_proto_connect(const struct proto *prot, struct sock *sk,
				   struct sockaddr_unsized *address,
				   int addrlen);
int rust_helper_inet_connect_disconnects(const struct sock *sk);
void rust_helper_inet_connect_disconnects_inc(struct sock *sk);
long rust_helper_inet_connect_sndtimeo(struct sock *sk, int flags);
bool rust_helper_inet_connect_wait_needed(const struct sock *sk);
int rust_helper_inet_connect_writebias(const struct sock *sk);
long rust_helper_inet_wait_for_connect(struct sock *sk, long timeo,
				       int writebias);
long rust_helper_inet_sock_intr_errno(long timeo);
bool rust_helper_inet_connect_signal_pending(void);
int rust_helper_inet_sock_error(struct sock *sk);

#ifdef CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST
void rust_bind_connect_test_reset(void);
void rust_bind_connect_test_fail_next(unsigned int stage);
int rust_bind_connect_test_count(unsigned int stage);
int rust_bind_connect_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_SOCKET_BIND_CONNECT */

#endif /* _LINUX_SOCKET_BIND_CONNECT_RUST_H */
