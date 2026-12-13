/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SOCKET_OPTION_STATE_RUST_H
#define _LINUX_SOCKET_OPTION_STATE_RUST_H

#include <linux/sockptr.h>

struct sock;
struct socket;
struct user_namespace;

#define RUST_SOCKET_OPTION_STAGE_COUNT 9

#define RUST_SOCKET_OPTION_STAGE_SET_ENTRY 0
#define RUST_SOCKET_OPTION_STAGE_SET_COPY 1
#define RUST_SOCKET_OPTION_STAGE_SET_LOCKED 2
#define RUST_SOCKET_OPTION_STAGE_SET_BUFFER 3
#define RUST_SOCKET_OPTION_STAGE_SET_TIMESTAMP 4
#define RUST_SOCKET_OPTION_STAGE_SET_RELEASE 5
#define RUST_SOCKET_OPTION_STAGE_GET_ENTRY 6
#define RUST_SOCKET_OPTION_STAGE_GET_LOOKUP 7
#define RUST_SOCKET_OPTION_STAGE_GET_PUBLISH 8

enum rust_socket_option_value {
	RUST_SOCKET_OPTION_SNDBUF,
	RUST_SOCKET_OPTION_RCVBUF,
	RUST_SOCKET_OPTION_REUSE,
	RUST_SOCKET_OPTION_REUSEPORT,
	RUST_SOCKET_OPTION_NO_CHECK_TX,
	RUST_SOCKET_OPTION_PRIORITY,
	RUST_SOCKET_OPTION_LINGER_TIME,
	RUST_SOCKET_OPTION_RCV_LOWAT,
	RUST_SOCKET_OPTION_TYPE,
	RUST_SOCKET_OPTION_PROTOCOL,
	RUST_SOCKET_OPTION_FAMILY,
	RUST_SOCKET_OPTION_STATE,
	RUST_SOCKET_OPTION_ERR,
	RUST_SOCKET_OPTION_ERR_SOFT,
	RUST_SOCKET_OPTION_MARK,
	RUST_SOCKET_OPTION_PEEK_OFF,
	RUST_SOCKET_OPTION_INCOMING_CPU,
	RUST_SOCKET_OPTION_NAPI_ID,
	RUST_SOCKET_OPTION_USER_LOCKS,
	RUST_SOCKET_OPTION_RESERVED_MEM,
	RUST_SOCKET_OPTION_BOUND_DEV_IF,
	RUST_SOCKET_OPTION_TXREHASH,
	RUST_SOCKET_OPTION_MAX_PACING_RATE,
	RUST_SOCKET_OPTION_PACING_RATE,
	RUST_SOCKET_OPTION_LL_USEC,
	RUST_SOCKET_OPTION_PREFER_BUSY_POLL,
	RUST_SOCKET_OPTION_BUSY_POLL_BUDGET,
	RUST_SOCKET_OPTION_SCM_CREDENTIALS,
	RUST_SOCKET_OPTION_SCM_SECURITY,
	RUST_SOCKET_OPTION_SCM_PIDFD,
	RUST_SOCKET_OPTION_SCM_RIGHTS,
	RUST_SOCKET_OPTION_CLOCKID,
	RUST_SOCKET_OPTION_TXTIME_DEADLINE_MODE,
	RUST_SOCKET_OPTION_TXTIME_REPORT_ERRORS,
	RUST_SOCKET_OPTION_TS_FLAGS,
	RUST_SOCKET_OPTION_TS_BIND_PHC,
	RUST_SOCKET_OPTION_SNDTIMEO,
	RUST_SOCKET_OPTION_RCVTIMEO,
};

struct socket *rust_helper_socket_option_socket(const struct sock *sk);
u64 rust_helper_socket_option_get_value(const struct sock *sk,
					enum rust_socket_option_value value);
void rust_helper_socket_option_set_value(struct sock *sk,
					 enum rust_socket_option_value value,
					 u64 input);
bool rust_helper_socket_option_get_flag(const struct sock *sk, int flag);
void rust_helper_socket_option_set_flag(struct sock *sk, int flag, bool value);
bool rust_helper_socket_option_is_tcp(const struct sock *sk);
bool rust_helper_socket_option_is_inet(const struct sock *sk);
bool rust_helper_socket_option_is_unix(const struct sock *sk);
bool rust_helper_socket_option_is_udp(const struct sock *sk);
bool rust_helper_socket_option_may_scm_recv(const struct sock *sk);
struct user_namespace *rust_helper_socket_option_user_ns(const struct sock *sk);
u32 rust_helper_socket_option_txrehash_default(const struct sock *sk);
u32 rust_helper_socket_option_wmem_max(void);
u32 rust_helper_socket_option_rmem_max(void);
u32 rust_helper_socket_option_min_sndbuf(void);
u32 rust_helper_socket_option_min_rcvbuf(void);
u32 rust_helper_socket_option_tsflags_any(void);
long rust_helper_socket_option_max_schedule_timeout(void);
int rust_helper_socket_option_hz(void);
int rust_helper_socket_option_copy_from(sockptr_t source, void *dest,
					size_t len);
int rust_helper_socket_option_copy_to(sockptr_t dest, const void *source,
				      size_t len);
void rust_helper_socket_option_write_space(struct sock *sk);
void rust_helper_socket_option_warn_negative_timeout(void);
int rust_helper_socket_option_set_peek_off(struct socket *sock, struct sock *sk,
					   int value);
bool rust_helper_socket_option_has_peek_off(struct socket *sock);
int rust_helper_socket_option_set_rcvlowat(struct socket *sock, struct sock *sk,
					   int value);
void rust_helper_socket_option_keepalive(struct sock *sk, bool value);
void rust_helper_socket_option_set_rcvbuf_callback(struct sock *sk);
void rust_helper_socket_option_rehash(struct sock *sk);
void rust_helper_socket_option_reset_route(struct sock *sk);
void rust_helper_socket_option_set_mark(struct sock *sk, u32 value);
int rust_helper_socket_option_bindtoindex_locked(struct sock *sk, int ifindex);
int rust_helper_socket_option_setbindtodevice(struct sock *sk, sockptr_t optval,
					      int optlen);
int rust_helper_socket_option_getbindtodevice(struct sock *sk, sockptr_t optval,
					      sockptr_t optlen, int len);
int rust_helper_socket_option_bind_phc(struct sock *sk, int phc_index);
void rust_helper_socket_option_release_reserved_memory(struct sock *sk,
						       int bytes);
int rust_helper_socket_option_reserve_memory(struct sock *sk, int bytes);
int rust_helper_socket_option_devmem_dontneed(struct sock *sk, sockptr_t optval,
					      unsigned int optlen);
void rust_helper_socket_option_pacing_needed(struct sock *sk);
bool rust_helper_socket_option_tcp_timestamp_allowed(const struct sock *sk);
u32 rust_helper_socket_option_tcp_timestamp_key(const struct sock *sk,
						bool option_tcp);
void rust_helper_socket_option_set_tskey(struct sock *sk, u32 key);
void rust_helper_socket_option_disable_timestamp(struct sock *sk,
						 unsigned long flags);
#ifdef CONFIG_NET_RX_BUSY_POLL
int rust_helper_socket_option_incoming_napi_id(struct sock *sk);
#endif
int rust_helper_socket_option_peercred(struct sock *sk, sockptr_t optval,
				       int len);
int rust_helper_socket_option_peerpidfd(struct sock *sk, sockptr_t optval,
					sockptr_t optlen, int len);
int rust_helper_socket_option_peergroups(struct sock *sk, sockptr_t optval,
					 sockptr_t optlen, int len);
int rust_helper_socket_option_peername(struct sock *sk, sockptr_t optval,
				       sockptr_t optlen, int len);
int rust_helper_socket_option_peersec(struct socket *sock, sockptr_t optval,
				      sockptr_t optlen, int len);
int rust_helper_socket_option_meminfo(struct sock *sk, sockptr_t optval,
				      int len);
u64 rust_helper_socket_option_cookie(struct sock *sk);
u64 rust_helper_socket_option_net_cookie(struct sock *sk);
int rust_helper_socket_option_bpf_extensions(void);
void rust_helper_socket_option_negative_advice(struct sock *sk);

#ifdef CONFIG_SOCKET_OPTION_STATE_KUNIT_TEST
void rust_socket_option_test_reset(void);
void rust_socket_option_test_fail_next(unsigned int stage);
unsigned int rust_socket_option_test_count(unsigned int stage);
unsigned int rust_socket_option_test_failure_count(void);
#endif

#endif /* _LINUX_SOCKET_OPTION_STATE_RUST_H */
