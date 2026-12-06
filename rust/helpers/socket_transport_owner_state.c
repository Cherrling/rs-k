// SPDX-License-Identifier: GPL-2.0-only

#include <linux/socket-transport-owner-state-rust.h>
#include <linux/sched.h>
#include <net/sock.h>

#define TEST_EVENT_OWNED_BY_ME \
	RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_EVENT_OWNED_BY_ME
#define TEST_EVENT_NOT_OWNED_BY_ME \
	RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_EVENT_NOT_OWNED_BY_ME
#define TEST_EVENT_RELEASE_CHECK \
	RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_EVENT_RELEASE_CHECK
#define TEST_EVENT_RELEASE RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_EVENT_RELEASE
#define TEST_RECORD_EVENT(event) rust_socket_transport_test_record_event(event)

__rust_helper int rust_helper_socket_transport_peek_read(const struct sock *sk)
{
	return READ_ONCE(sk->sk_peek_off);
}

__rust_helper void rust_helper_socket_transport_peek_write(struct sock *sk,
							   int value)
{
	WRITE_ONCE(sk->sk_peek_off, value);
}

__rust_helper bool
rust_helper_socket_transport_owned_read(const struct sock *sk)
{
	return sk->sk_lock.owned;
}

__rust_helper void rust_helper_socket_transport_owned_write(struct sock *sk,
							    bool owned)
{
	sk->sk_lock.owned = owned;
}

#ifdef CONFIG_SOCKET_TRANSPORT_OWNER_STATE_KUNIT_TEST
static struct task_struct *rust_socket_transport_test_owner;
static unsigned int rust_socket_transport_test_failures;
static unsigned int rust_socket_transport_test_failure_count_value;
static unsigned int rust_socket_transport_test_events[8];
static unsigned int rust_socket_transport_test_event_count_value;

bool rust_socket_transport_test_active(void)
{
	return READ_ONCE(rust_socket_transport_test_owner) == current;
}

void rust_socket_transport_test_record_event(unsigned int event)
{
	unsigned int index;

	if (!rust_socket_transport_test_active())
		return;

	index = READ_ONCE(rust_socket_transport_test_event_count_value);
	if (index < ARRAY_SIZE(rust_socket_transport_test_events))
		WRITE_ONCE(rust_socket_transport_test_events[index], event);
	WRITE_ONCE(rust_socket_transport_test_event_count_value, index + 1);
}
#endif

__rust_helper void
rust_helper_socket_transport_owned_by_me(const struct sock *sk)
{
#ifdef CONFIG_SOCKET_TRANSPORT_OWNER_STATE_KUNIT_TEST
	if (rust_socket_transport_test_active()) {
		TEST_RECORD_EVENT(TEST_EVENT_OWNED_BY_ME);
		return;
	}
#endif
#ifdef CONFIG_LOCKDEP
	WARN_ON_ONCE(!lockdep_sock_is_held(sk) && debug_locks);
#endif
}

__rust_helper void
rust_helper_socket_transport_not_owned_by_me(const struct sock *sk)
{
#ifdef CONFIG_SOCKET_TRANSPORT_OWNER_STATE_KUNIT_TEST
	if (rust_socket_transport_test_active()) {
		TEST_RECORD_EVENT(TEST_EVENT_NOT_OWNED_BY_ME);
		return;
	}
#endif
#ifdef CONFIG_LOCKDEP
	WARN_ON_ONCE(lockdep_sock_is_held(sk) && debug_locks);
#endif
}

__rust_helper void
rust_helper_socket_transport_check_release(const struct sock *sk)
{
#ifdef CONFIG_SOCKET_TRANSPORT_OWNER_STATE_KUNIT_TEST
	if (rust_socket_transport_test_active()) {
		TEST_RECORD_EVENT(TEST_EVENT_RELEASE_CHECK);
		return;
	}
#endif
	DEBUG_NET_WARN_ON_ONCE(!sk->sk_lock.owned);
}

__rust_helper void rust_helper_socket_transport_release(struct sock *sk)
{
#ifdef CONFIG_SOCKET_TRANSPORT_OWNER_STATE_KUNIT_TEST
	TEST_RECORD_EVENT(TEST_EVENT_RELEASE);
#endif
	mutex_release(&sk->sk_lock.dep_map, _RET_IP_);
}

#ifdef CONFIG_SOCKET_TRANSPORT_OWNER_STATE_KUNIT_TEST
bool rust_helper_socket_transport_test_failure(unsigned int stage)
{
	if (READ_ONCE(rust_socket_transport_test_owner) != current ||
	    READ_ONCE(rust_socket_transport_test_failures) != stage)
		return false;

	WRITE_ONCE(rust_socket_transport_test_failures, 0);
	rust_socket_transport_test_failure_count_value++;
	return true;
}

void rust_socket_transport_test_fail_next(unsigned int stage)
{
	WRITE_ONCE(rust_socket_transport_test_failures, stage);
	WRITE_ONCE(rust_socket_transport_test_owner, current);
}

void rust_socket_transport_test_reset(void)
{
	WRITE_ONCE(rust_socket_transport_test_failures, 0);
	rust_socket_transport_test_failure_count_value = 0;
	rust_socket_transport_test_event_count_value = 0;
	WRITE_ONCE(rust_socket_transport_test_owner, current);
}

unsigned int rust_socket_transport_test_failure_count(void)
{
	return READ_ONCE(rust_socket_transport_test_failure_count_value);
}

unsigned int rust_socket_transport_test_event_count(void)
{
	return READ_ONCE(rust_socket_transport_test_event_count_value);
}

unsigned int rust_socket_transport_test_event(unsigned int index)
{
	if (index >= ARRAY_SIZE(rust_socket_transport_test_events))
		return 0;

	return READ_ONCE(rust_socket_transport_test_events[index]);
}
#endif
