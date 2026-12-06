/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helper ABI for native Rust socket transport and ownership state.
 */

#ifndef _LINUX_SOCKET_TRANSPORT_OWNER_STATE_RUST_H
#define _LINUX_SOCKET_TRANSPORT_OWNER_STATE_RUST_H

#include <linux/types.h>

struct sock;

#define RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_PEEK_OFFSET 1
#define RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_PEEK_BWD 2
#define RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_PEEK_FWD 3
#define RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_OWNED_BY_ME 4
#define RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_NOT_OWNED_BY_ME 5
#define RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_OWNED_BY_USER 6
#define RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_OWNED_NOCHECK 7
#define RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_RELEASE 8

#define RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_EVENT_OWNED_BY_ME 1
#define RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_EVENT_NOT_OWNED_BY_ME 2
#define RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_EVENT_RELEASE_CHECK 3
#define RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_EVENT_RELEASE 4

#ifdef CONFIG_RUST_SOCKET_TRANSPORT_OWNER_STATE

#ifndef MODULE

int sk_peek_offset(const struct sock *sk, int flags);
void sk_peek_offset_bwd(struct sock *sk, int val);
void sk_peek_offset_fwd(struct sock *sk, int val);
void sock_owned_by_me(const struct sock *sk);
void sock_not_owned_by_me(const struct sock *sk);
bool sock_owned_by_user(const struct sock *sk);
bool sock_owned_by_user_nocheck(const struct sock *sk);
void sock_release_ownership(struct sock *sk);

#endif /* !MODULE */

int rust_helper_socket_transport_peek_read(const struct sock *sk);
void rust_helper_socket_transport_peek_write(struct sock *sk, int value);
bool rust_helper_socket_transport_owned_read(const struct sock *sk);
void rust_helper_socket_transport_owned_write(struct sock *sk, bool owned);
void rust_helper_socket_transport_owned_by_me(const struct sock *sk);
void rust_helper_socket_transport_not_owned_by_me(const struct sock *sk);
void rust_helper_socket_transport_check_release(const struct sock *sk);
void rust_helper_socket_transport_release(struct sock *sk);

#ifdef CONFIG_SOCKET_TRANSPORT_OWNER_STATE_KUNIT_TEST

bool rust_helper_socket_transport_test_failure(unsigned int stage);
bool rust_socket_transport_test_active(void);
void rust_socket_transport_test_record_event(unsigned int event);
void rust_socket_transport_test_fail_next(unsigned int stage);
void rust_socket_transport_test_reset(void);
unsigned int rust_socket_transport_test_failure_count(void);
unsigned int rust_socket_transport_test_event_count(void);
unsigned int rust_socket_transport_test_event(unsigned int index);

#endif

#endif /* CONFIG_RUST_SOCKET_TRANSPORT_OWNER_STATE */

#endif /* _LINUX_SOCKET_TRANSPORT_OWNER_STATE_RUST_H */
