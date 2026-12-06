// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/net.h>
#include <linux/sched.h>
#include <linux/socket-transport-owner-state-rust.h>
#include <net/sock.h>

#define SOCKET_TRANSPORT_TEST_TIMEOUT_MS 5000
#define SOCKET_TRANSPORT_TEST_WORKERS 4
#define SOCKET_TRANSPORT_TEST_ITERATIONS 4096
#define TEST_FAIL_PEEK_OFFSET \
	RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_PEEK_OFFSET
#define TEST_FAIL_PEEK_BWD RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_PEEK_BWD
#define TEST_FAIL_PEEK_FWD RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_PEEK_FWD
#define TEST_FAIL_OWNED_BY_ME \
	RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_OWNED_BY_ME
#define TEST_FAIL_NOT_OWNED_BY_ME \
	RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_NOT_OWNED_BY_ME
#define TEST_FAIL_OWNED_BY_USER \
	RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_OWNED_BY_USER
#define TEST_FAIL_OWNED_NOCHECK \
	RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_OWNED_NOCHECK
#define TEST_FAIL_RELEASE RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_RELEASE
#define TEST_FAIL_NEXT(stage) rust_socket_transport_test_fail_next(stage)
#define TEST_EVENT_OWNED_BY_ME \
	RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_EVENT_OWNED_BY_ME
#define TEST_EVENT_NOT_OWNED_BY_ME \
	RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_EVENT_NOT_OWNED_BY_ME
#define TEST_EVENT_RELEASE_CHECK \
	RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_EVENT_RELEASE_CHECK
#define TEST_EVENT_RELEASE RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_EVENT_RELEASE

struct socket_transport_context {
	struct completion started;
	struct completion done;
	struct sock *sk;
	atomic_t iterations;
	atomic_t errors;
};

static void socket_transport_test_create(struct kunit *test,
					 struct socket **sock)
{
	int error;

	error = sock_create_kern(current->nsproxy->net_ns, AF_INET, SOCK_DGRAM,
				 IPPROTO_UDP, sock);
	KUNIT_ASSERT_EQ(test, 0, error);
}

static bool socket_transport_test_wait(struct completion *completion)
{
	unsigned long timeout =
		msecs_to_jiffies(SOCKET_TRANSPORT_TEST_TIMEOUT_MS);

	return wait_for_completion_timeout(completion, timeout);
}

static void socket_transport_test_peek(struct kunit *test)
{
	struct socket *sock;
	struct sock *sk;

	socket_transport_test_create(test, &sock);
	sk = sock->sk;
	lock_sock(sk);

	WRITE_ONCE(sk->sk_peek_off, -1);
	KUNIT_EXPECT_EQ(test, -1, sk_peek_offset(sk, MSG_PEEK));
	KUNIT_EXPECT_EQ(test, 0, sk_peek_offset(sk, 0));

	WRITE_ONCE(sk->sk_peek_off, 20);
	KUNIT_EXPECT_EQ(test, 20, sk_peek_offset(sk, MSG_PEEK));
	sk_peek_offset_bwd(sk, 5);
	KUNIT_EXPECT_EQ(test, 15, sk_peek_offset(sk, MSG_PEEK));
	sk_peek_offset_bwd(sk, 100);
	KUNIT_EXPECT_EQ(test, 0, sk_peek_offset(sk, MSG_PEEK));
	sk_peek_offset_fwd(sk, 9);
	KUNIT_EXPECT_EQ(test, 9, sk_peek_offset(sk, MSG_PEEK));

	WRITE_ONCE(sk->sk_peek_off, -1);
	sk_peek_offset_fwd(sk, 9);
	KUNIT_EXPECT_EQ(test, -1, sk_peek_offset(sk, MSG_PEEK));
	sk_peek_offset_bwd(sk, 9);
	KUNIT_EXPECT_EQ(test, -1, sk_peek_offset(sk, MSG_PEEK));

	release_sock(sk);
	sock_release(sock);
}

static void socket_transport_test_ownership(struct kunit *test)
{
	struct socket *sock;
	struct sock *sk;

	socket_transport_test_create(test, &sock);
	sk = sock->sk;

	lock_sock(sk);
	sock_owned_by_me(sk);
	KUNIT_EXPECT_TRUE(test, sock_owned_by_user(sk));
	KUNIT_EXPECT_TRUE(test, sock_owned_by_user_nocheck(sk));
	release_sock(sk);
	KUNIT_EXPECT_FALSE(test, sock_owned_by_user_nocheck(sk));
	sock_not_owned_by_me(sk);

#ifdef CONFIG_RUST_SOCKET_TRANSPORT_OWNER_STATE
	rust_socket_transport_test_reset();
	lock_sock(sk);
	sock_owned_by_me(sk);
	KUNIT_EXPECT_TRUE(test, sock_owned_by_user(sk));
	release_sock(sk);
	sock_not_owned_by_me(sk);
	KUNIT_EXPECT_EQ(test, 5, rust_socket_transport_test_event_count());
	KUNIT_EXPECT_EQ(test, TEST_EVENT_OWNED_BY_ME,
			rust_socket_transport_test_event(0));
	KUNIT_EXPECT_EQ(test, TEST_EVENT_OWNED_BY_ME,
			rust_socket_transport_test_event(1));
	KUNIT_EXPECT_EQ(test, TEST_EVENT_RELEASE_CHECK,
			rust_socket_transport_test_event(2));
	KUNIT_EXPECT_EQ(test, TEST_EVENT_RELEASE,
			rust_socket_transport_test_event(3));
	KUNIT_EXPECT_EQ(test, TEST_EVENT_NOT_OWNED_BY_ME,
			rust_socket_transport_test_event(4));
#endif

	sock_release(sock);
}

#ifdef CONFIG_RUST_SOCKET_TRANSPORT_OWNER_STATE
static void socket_transport_test_failure_recovery(struct kunit *test)
{
	struct socket *sock;
	struct sock *sk;
	unsigned int events;

	socket_transport_test_create(test, &sock);
	sk = sock->sk;
	rust_socket_transport_test_reset();

	WRITE_ONCE(sk->sk_peek_off, 7);
	TEST_FAIL_NEXT(TEST_FAIL_PEEK_OFFSET);
	KUNIT_EXPECT_EQ(test, 0, sk_peek_offset(sk, MSG_PEEK));
	KUNIT_EXPECT_EQ(test, 7, sk_peek_offset(sk, MSG_PEEK));

	TEST_FAIL_NEXT(TEST_FAIL_PEEK_BWD);
	sk_peek_offset_bwd(sk, 1);
	KUNIT_EXPECT_EQ(test, 7, sk_peek_offset(sk, MSG_PEEK));
	sk_peek_offset_bwd(sk, 1);
	KUNIT_EXPECT_EQ(test, 6, sk_peek_offset(sk, MSG_PEEK));

	TEST_FAIL_NEXT(TEST_FAIL_PEEK_FWD);
	sk_peek_offset_fwd(sk, 2);
	KUNIT_EXPECT_EQ(test, 6, sk_peek_offset(sk, MSG_PEEK));
	sk_peek_offset_fwd(sk, 2);
	KUNIT_EXPECT_EQ(test, 8, sk_peek_offset(sk, MSG_PEEK));

	lock_sock(sk);
	events = rust_socket_transport_test_event_count();
	TEST_FAIL_NEXT(TEST_FAIL_OWNED_BY_ME);
	sock_owned_by_me(sk);
	KUNIT_EXPECT_EQ(test, events, rust_socket_transport_test_event_count());
	sock_owned_by_me(sk);
	KUNIT_EXPECT_EQ(test, events + 1,
			rust_socket_transport_test_event_count());
	release_sock(sk);

	events = rust_socket_transport_test_event_count();
	TEST_FAIL_NEXT(TEST_FAIL_NOT_OWNED_BY_ME);
	sock_not_owned_by_me(sk);
	KUNIT_EXPECT_EQ(test, events, rust_socket_transport_test_event_count());
	sock_not_owned_by_me(sk);
	KUNIT_EXPECT_EQ(test, events + 1,
			rust_socket_transport_test_event_count());

	lock_sock(sk);
	TEST_FAIL_NEXT(TEST_FAIL_OWNED_BY_USER);
	KUNIT_EXPECT_FALSE(test, sock_owned_by_user(sk));
	KUNIT_EXPECT_TRUE(test, sock_owned_by_user(sk));

	TEST_FAIL_NEXT(TEST_FAIL_OWNED_NOCHECK);
	KUNIT_EXPECT_FALSE(test, sock_owned_by_user_nocheck(sk));
	KUNIT_EXPECT_TRUE(test, sock_owned_by_user_nocheck(sk));

	TEST_FAIL_NEXT(TEST_FAIL_RELEASE);
	release_sock(sk);
	KUNIT_EXPECT_TRUE(test, sock_owned_by_user_nocheck(sk));
	release_sock(sk);
	KUNIT_EXPECT_FALSE(test, sock_owned_by_user_nocheck(sk));

	KUNIT_EXPECT_EQ(test, 8, rust_socket_transport_test_failure_count());
	sock_release(sock);
}
#endif

static int socket_transport_test_worker(void *data)
{
	struct socket_transport_context *context = data;
	unsigned int count = 0;

	complete(&context->started);
	while (count < SOCKET_TRANSPORT_TEST_ITERATIONS) {
		struct sock *sk = context->sk;

		lock_sock(sk);
		WRITE_ONCE(sk->sk_peek_off, 1);
		sk_peek_offset_bwd(sk, 2);
		sk_peek_offset_fwd(sk, 3);
		if (sk_peek_offset(sk, MSG_PEEK) != 3 ||
		    !sock_owned_by_user(sk) || !sock_owned_by_user_nocheck(sk))
			atomic_inc(&context->errors);
		release_sock(sk);

		count++;
		atomic_set(&context->iterations, count);
		if (!(count & 63))
			cond_resched();
	}

	complete(&context->done);
	return 0;
}

static void socket_transport_test_concurrent(struct kunit *test)
{
	struct socket_transport_context
		contexts[SOCKET_TRANSPORT_TEST_WORKERS] = {};
	struct task_struct *tasks[SOCKET_TRANSPORT_TEST_WORKERS] = {};
	struct socket *sock;
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	socket_transport_test_create(test, &sock);
	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		contexts[index].sk = sock->sk;
		init_completion(&contexts[index].started);
		init_completion(&contexts[index].done);
		tasks[index] = kthread_run(socket_transport_test_worker,
					   &contexts[index],
					   "socket-transport-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		if (!socket_transport_test_wait(&contexts[index].started))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		if (!socket_transport_test_wait(&contexts[index].done))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_GE(test, atomic_read(&contexts[index].iterations),
				SOCKET_TRANSPORT_TEST_ITERATIONS);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&contexts[index].errors));
	}

	KUNIT_EXPECT_FALSE(test, timed_out);
	sock_release(sock);
}

static struct kunit_case socket_transport_test_cases[] = {
	KUNIT_CASE(socket_transport_test_peek),
	KUNIT_CASE(socket_transport_test_ownership),
#ifdef CONFIG_RUST_SOCKET_TRANSPORT_OWNER_STATE
	KUNIT_CASE(socket_transport_test_failure_recovery),
#endif
	KUNIT_CASE(socket_transport_test_concurrent),
	{}
};

static struct kunit_suite socket_transport_test_suite = {
	.name = "socket_transport_owner_state",
	.test_cases = socket_transport_test_cases,
};

kunit_test_suite(socket_transport_test_suite);

MODULE_DESCRIPTION("KUnit tests for socket transport and ownership state");
MODULE_LICENSE("GPL");
