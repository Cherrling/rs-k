// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/fs.h>
#include <linux/in.h>
#include <linux/kthread.h>
#include <linux/net.h>
#include <linux/poll.h>
#include <linux/rcupdate.h>
#include <linux/refcount.h>
#include <linux/sched.h>
#include <linux/slab.h>
#include <linux/socket-wake-state-rust.h>
#include <linux/types.h>
#include <linux/wait.h>
#include <net/sock.h>

#define SOCKET_WAKE_TEST_WORKERS 4
#define SOCKET_WAKE_TEST_ROUNDS 64
#define SOCKET_WAKE_TEST_TIMEOUT (5 * HZ)

struct socket_wake_test_waiter {
	wait_queue_entry_t entry;
	atomic_t calls;
};

struct socket_wake_test_fixture {
	struct sock *sk;
	struct socket_wq *wq;
	struct socket *socket;
	struct file *file;
	struct fasync_struct *fasync;
	struct socket_wake_test_waiter waiter;
};

struct socket_wake_test_worker {
	struct completion done;
	struct socket_wq *wq;
	atomic_t failures;
};

static int socket_wake_test_wake_function(struct wait_queue_entry *entry,
					  unsigned int mode, int flags,
					  void *key)
{
	struct socket_wake_test_waiter *waiter;

	waiter = container_of(entry, struct socket_wake_test_waiter, entry);
	atomic_inc(&waiter->calls);
	return 0;
}

static noinline_for_stack void
socket_wake_test_fixture_attach_waiter(struct socket_wake_test_fixture *fixture)
{
	wait_queue_entry_t *entry = &fixture->waiter.entry;

	entry->flags = 0;
	entry->private = current;
	entry->func = socket_wake_test_wake_function;
	atomic_set(&fixture->waiter.calls, 0);
	add_wait_queue(&fixture->wq->wait, entry);
}

static noinline_for_stack void
socket_wake_test_fixture_remove_waiter(struct socket_wake_test_fixture *fixture)
{
	remove_wait_queue(&fixture->wq->wait, &fixture->waiter.entry);
}

static noinline_for_stack struct socket_wake_test_fixture *
socket_wake_test_fixture_new(struct kunit *test)
{
	struct socket_wake_test_fixture *fixture;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	if (!fixture)
		return NULL;
	fixture->sk = kunit_kzalloc(test, sizeof(*fixture->sk), GFP_KERNEL);
	fixture->wq = kunit_kzalloc(test, sizeof(*fixture->wq), GFP_KERNEL);
	fixture->fasync =
		kunit_kzalloc(test, sizeof(*fixture->fasync), GFP_KERNEL);
	if (!fixture->sk || !fixture->wq || !fixture->fasync)
		return NULL;

	init_waitqueue_head(&fixture->wq->wait);
	refcount_set(&fixture->sk->sk_wmem_alloc, 0);
	fixture->sk->sk_sndbuf = 2;
	rcu_assign_pointer(fixture->sk->sk_wq, fixture->wq);

	rwlock_init(&fixture->fasync->fa_lock);
	fixture->fasync->magic = FASYNC_MAGIC;
	return fixture;
}

static noinline_for_stack void
socket_wake_test_fixture_enable_async(struct socket_wake_test_fixture *fixture)
{
	sock_set_flag(fixture->sk, SOCK_FASYNC);
	fixture->wq->fasync_list = fixture->fasync;
}

static noinline_for_stack int
socket_wake_test_fixture_with_file(struct kunit *test,
				   struct socket_wake_test_fixture *fixture)
{
	fixture->socket =
		kunit_kzalloc(test, sizeof(*fixture->socket), GFP_KERNEL);
	fixture->file = kunit_kzalloc(test, sizeof(*fixture->file), GFP_KERNEL);
	if (!fixture->socket || !fixture->file)
		return -ENOMEM;

	fixture->socket->file = fixture->file;
	fixture->socket->sk = fixture->sk;
	fixture->sk->sk_socket = fixture->socket;
	return 0;
}

static noinline_for_stack int
socket_wake_test_waiter_calls(struct socket_wake_test_fixture *fixture)
{
	return atomic_read(&fixture->waiter.calls);
}

static noinline_for_stack void socket_wake_test_callback_sk_destroy(void *data)
{
	sock_put(data);
}

static noinline_for_stack void
socket_wake_test_callback_assignment(struct kunit *test)
{
	struct proto *proto;
	struct sock *sk;
	int ret;

	proto = kunit_kzalloc(test, sizeof(*proto), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, proto);
	proto->obj_size = sizeof(struct sock);
	sk = sk_alloc(&init_net, AF_INET, GFP_KERNEL, proto, 1);
	KUNIT_ASSERT_NOT_NULL(test, sk);
	ret = kunit_add_action_or_reset(
		test, socket_wake_test_callback_sk_destroy, sk);
	KUNIT_ASSERT_EQ(test, 0, ret);

	sock_init_data_uid(NULL, sk, KUIDT_INIT(0));
	KUNIT_EXPECT_TRUE(test, sk->sk_state_change == sock_def_wakeup);
	KUNIT_EXPECT_TRUE(test, sk->sk_error_report == sock_def_error_report);
	KUNIT_EXPECT_TRUE(test, sk->sk_data_ready == sock_def_readable);
	KUNIT_EXPECT_TRUE(test, sk->sk_write_space == sock_def_write_space);
}

static noinline_for_stack void socket_wake_test_async_flags(struct kunit *test)
{
	struct socket_wake_test_fixture *fixture =
		socket_wake_test_fixture_new(test);

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	KUNIT_EXPECT_EQ(test, -1,
			sock_wake_async(NULL, SOCK_WAKE_IO, POLL_OUT));
	KUNIT_EXPECT_EQ(test, -1,
			sock_wake_async(fixture->wq, SOCK_WAKE_IO, POLL_OUT));

	socket_wake_test_fixture_enable_async(fixture);
	KUNIT_EXPECT_EQ(test, 0,
			sock_wake_async(fixture->wq, SOCK_WAKE_WAITD, POLL_IN));
	set_bit(SOCKWQ_ASYNC_WAITDATA, &fixture->wq->flags);
	KUNIT_EXPECT_EQ(test, 0,
			sock_wake_async(fixture->wq, SOCK_WAKE_WAITD, POLL_IN));
	clear_bit(SOCKWQ_ASYNC_WAITDATA, &fixture->wq->flags);

	KUNIT_EXPECT_EQ(test, 0,
			sock_wake_async(fixture->wq, SOCK_WAKE_SPACE,
					POLL_OUT));
	KUNIT_EXPECT_FALSE(test,
			   test_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags));
	set_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags);
	KUNIT_EXPECT_EQ(test, 0,
			sock_wake_async(fixture->wq, SOCK_WAKE_SPACE,
					POLL_OUT));
	KUNIT_EXPECT_FALSE(test,
			   test_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags));

	KUNIT_EXPECT_EQ(test, 0,
			sock_wake_async(fixture->wq, SOCK_WAKE_IO, POLL_OUT));
	KUNIT_EXPECT_EQ(test, 0,
			sock_wake_async(fixture->wq, SOCK_WAKE_URG, POLL_PRI));
	KUNIT_EXPECT_EQ(test, 0, sock_wake_async(fixture->wq, 99, POLL_OUT));
}

static noinline_for_stack void
socket_wake_test_default_wakeups(struct kunit *test)
{
	struct socket_wake_test_fixture *fixture =
		socket_wake_test_fixture_new(test);

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	socket_wake_test_fixture_attach_waiter(fixture);
	sock_def_wakeup(fixture->sk);
	KUNIT_EXPECT_EQ(test, 1, socket_wake_test_waiter_calls(fixture));
	socket_wake_test_fixture_remove_waiter(fixture);

	socket_wake_test_fixture_attach_waiter(fixture);
	sock_def_error_report(fixture->sk);
	KUNIT_EXPECT_EQ(test, 1, socket_wake_test_waiter_calls(fixture));
	socket_wake_test_fixture_remove_waiter(fixture);

	socket_wake_test_fixture_attach_waiter(fixture);
	sock_def_readable(fixture->sk);
	KUNIT_EXPECT_EQ(test, 1, socket_wake_test_waiter_calls(fixture));
	socket_wake_test_fixture_remove_waiter(fixture);
}

static noinline_for_stack void
socket_wake_test_write_space_paths(struct kunit *test)
{
	struct socket_wake_test_fixture *fixture =
		socket_wake_test_fixture_new(test);

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	socket_wake_test_fixture_attach_waiter(fixture);
	fixture->sk->sk_sndbuf = 0;
	sock_def_write_space(fixture->sk);
	KUNIT_EXPECT_EQ(test, 0, socket_wake_test_waiter_calls(fixture));
	socket_wake_test_fixture_remove_waiter(fixture);

	fixture->sk->sk_sndbuf = 2;
	socket_wake_test_fixture_enable_async(fixture);
	socket_wake_test_fixture_attach_waiter(fixture);
	set_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags);
	sock_def_write_space(fixture->sk);
	KUNIT_EXPECT_EQ(test, 1, socket_wake_test_waiter_calls(fixture));
	KUNIT_EXPECT_FALSE(test,
			   test_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags));
	socket_wake_test_fixture_remove_waiter(fixture);

	socket_wake_test_fixture_attach_waiter(fixture);
	set_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags);
	rcu_read_lock();
	sock_def_write_space_wfree(fixture->sk, 0);
	rcu_read_unlock();
	KUNIT_EXPECT_EQ(test, 1, socket_wake_test_waiter_calls(fixture));
	KUNIT_EXPECT_FALSE(test,
			   test_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags));
	socket_wake_test_fixture_remove_waiter(fixture);

	socket_wake_test_fixture_attach_waiter(fixture);
	set_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags);
	rcu_read_lock();
	sock_def_write_space_wfree(fixture->sk, 1);
	rcu_read_unlock();
	KUNIT_EXPECT_EQ(test, 0, socket_wake_test_waiter_calls(fixture));
	KUNIT_EXPECT_TRUE(test,
			  test_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags));
	socket_wake_test_fixture_remove_waiter(fixture);
}

static noinline_for_stack void socket_wake_test_signal_paths(struct kunit *test)
{
	struct socket_wake_test_fixture *fixture =
		socket_wake_test_fixture_new(test);

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	socket_wake_test_fixture_enable_async(fixture);
	sk_send_sigurg(fixture->sk);
	KUNIT_EXPECT_FALSE(test,
			   test_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags));

	KUNIT_ASSERT_EQ(test, 0,
			socket_wake_test_fixture_with_file(test, fixture));
	sk_send_sigurg(fixture->sk);
	KUNIT_EXPECT_FALSE(test,
			   test_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags));
}

static int socket_wake_test_worker(void *data)
{
	struct socket_wake_test_worker *worker = data;
	int i;

	for (i = 0; i < SOCKET_WAKE_TEST_ROUNDS; i++) {
		if (sock_wake_async(worker->wq, SOCK_WAKE_SPACE, POLL_OUT))
			atomic_inc(&worker->failures);
	}
	complete(&worker->done);
	return 0;
}

static noinline_for_stack void socket_wake_test_concurrent(struct kunit *test)
{
	struct socket_wake_test_fixture *fixture =
		socket_wake_test_fixture_new(test);
	struct socket_wake_test_worker *workers;
	struct task_struct **tasks;
	int i;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	workers = kunit_kzalloc(
		test, sizeof(*workers) * SOCKET_WAKE_TEST_WORKERS, GFP_KERNEL);
	tasks = kunit_kzalloc(test, sizeof(*tasks) * SOCKET_WAKE_TEST_WORKERS,
			      GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	KUNIT_ASSERT_NOT_NULL(test, tasks);
	socket_wake_test_fixture_enable_async(fixture);
	set_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags);

	for (i = 0; i < SOCKET_WAKE_TEST_WORKERS; i++) {
		init_completion(&workers[i].done);
		workers[i].wq = fixture->wq;
		atomic_set(&workers[i].failures, 0);
		tasks[i] = kthread_run(socket_wake_test_worker, &workers[i],
				       "socket-wake-worker");
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[i]));
	}

	for (i = 0; i < SOCKET_WAKE_TEST_WORKERS; i++) {
		KUNIT_EXPECT_NE(
			test, 0,
			wait_for_completion_timeout(&workers[i].done,
						    SOCKET_WAKE_TEST_TIMEOUT));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[i].failures));
	}
	KUNIT_EXPECT_FALSE(test,
			   test_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags));
}

#if defined(CONFIG_RUST_SOCKET_WAKE_STATE) && \
	defined(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)

static noinline_for_stack void
socket_wake_test_native_entries(struct kunit *test)
{
	struct socket_wake_test_fixture *fixture =
		socket_wake_test_fixture_new(test);
	u32 entry;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	socket_wake_test_fixture_attach_waiter(fixture);
	set_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags);
	rust_socket_wake_test_reset();
	rust_socket_wake_test_scope(true);
	rust_socket_wake_test_capture(true);

	sock_def_wakeup(fixture->sk);
	sock_def_error_report(fixture->sk);
	sock_def_readable(fixture->sk);
	sock_def_write_space(fixture->sk);
	rcu_read_lock();
	sock_def_write_space_wfree(fixture->sk, 0);
	rcu_read_unlock();
	sk_send_sigurg(fixture->sk);
	socket_wake_test_fixture_enable_async(fixture);
	KUNIT_EXPECT_EQ(test, 0,
			sock_wake_async(fixture->wq, SOCK_WAKE_IO, POLL_OUT));
	rust_socket_wake_test_capture(false);

	for (entry = 1; entry <= RUST_SOCKET_WAKE_TEST_ENTRY_COUNT; entry++) {
		KUNIT_EXPECT_EQ(test, 1,
				rust_socket_wake_test_count(
					entry,
					RUST_SOCKET_WAKE_TEST_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, 1,
				rust_socket_wake_test_count(
					entry,
					RUST_SOCKET_WAKE_TEST_STAGE_PROGRESS));
		KUNIT_EXPECT_EQ(test, 1,
				rust_socket_wake_test_count(
					entry,
					RUST_SOCKET_WAKE_TEST_STAGE_COMPLETE));
	}
	socket_wake_test_fixture_remove_waiter(fixture);
}

static noinline_for_stack void socket_wake_test_native_failure_entry(
	struct kunit *test, struct socket_wake_test_fixture *fixture, u32 entry)
{
	switch (entry) {
	case RUST_SOCKET_WAKE_TEST_ENTRY_WAKEUP:
		sock_def_wakeup(fixture->sk);
		break;
	case RUST_SOCKET_WAKE_TEST_ENTRY_ERROR_REPORT:
		sock_def_error_report(fixture->sk);
		break;
	case RUST_SOCKET_WAKE_TEST_ENTRY_READABLE:
		sock_def_readable(fixture->sk);
		break;
	case RUST_SOCKET_WAKE_TEST_ENTRY_WRITE_SPACE:
		sock_def_write_space(fixture->sk);
		break;
	case RUST_SOCKET_WAKE_TEST_ENTRY_WRITE_SPACE_WFREE:
		rcu_read_lock();
		sock_def_write_space_wfree(fixture->sk, 0);
		rcu_read_unlock();
		break;
	case RUST_SOCKET_WAKE_TEST_ENTRY_SEND_SIGURG:
		sk_send_sigurg(fixture->sk);
		break;
	case RUST_SOCKET_WAKE_TEST_ENTRY_WAKE_ASYNC:
		KUNIT_EXPECT_EQ(test, -1,
				sock_wake_async(fixture->wq, SOCK_WAKE_SPACE,
						POLL_OUT));
		break;
	}
}

static noinline_for_stack void
socket_wake_test_native_failures(struct kunit *test)
{
	struct socket_wake_test_fixture *fixture =
		socket_wake_test_fixture_new(test);
	u32 stages[] = {
		RUST_SOCKET_WAKE_TEST_STAGE_ENTRY,
		RUST_SOCKET_WAKE_TEST_STAGE_PROGRESS,
	};
	u32 stage, entry;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	socket_wake_test_fixture_attach_waiter(fixture);
	set_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags);
	rust_socket_wake_test_reset();
	rust_socket_wake_test_scope(true);
	rust_socket_wake_test_capture(true);

	for (stage = 0; stage < ARRAY_SIZE(stages); stage++) {
		for (entry = 1; entry <= RUST_SOCKET_WAKE_TEST_ENTRY_COUNT;
		     entry++) {
			rust_socket_wake_test_fail_next(entry, stages[stage]);
			socket_wake_test_native_failure_entry(test, fixture,
							      entry);
			KUNIT_EXPECT_EQ(test, 0,
					socket_wake_test_waiter_calls(fixture));
			KUNIT_EXPECT_TRUE(test, test_bit(SOCKWQ_ASYNC_NOSPACE,
							 &fixture->wq->flags));
		}
	}

	rust_socket_wake_test_capture(false);
	KUNIT_EXPECT_EQ(test,
			RUST_SOCKET_WAKE_TEST_ENTRY_COUNT * ARRAY_SIZE(stages),
			rust_socket_wake_test_failure_count());
	for (entry = 1; entry <= RUST_SOCKET_WAKE_TEST_ENTRY_COUNT; entry++) {
		KUNIT_EXPECT_EQ(test, 0,
				rust_socket_wake_test_count(
					entry,
					RUST_SOCKET_WAKE_TEST_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(test, 2,
				rust_socket_wake_test_count(
					entry,
					RUST_SOCKET_WAKE_TEST_STAGE_ROLLBACK));
	}
	socket_wake_test_fixture_remove_waiter(fixture);
}

static noinline_for_stack void socket_wake_test_check_trace(struct kunit *test,
							    const u32 *expected,
							    unsigned int count)
{
	unsigned int i;

	KUNIT_EXPECT_EQ(test, count, rust_socket_wake_test_trace_count());
	for (i = 0; i < count; i++)
		KUNIT_EXPECT_EQ(test, expected[i],
				rust_socket_wake_test_trace_at(i));
}

static noinline_for_stack void
socket_wake_test_native_callback_trace(struct kunit *test)
{
	static const u32 readable[] = {
		RUST_SOCKET_WAKE_TEST_TRACE_DATA_READY,
		RUST_SOCKET_WAKE_TEST_TRACE_RCU_LOCK,
		RUST_SOCKET_WAKE_TEST_TRACE_WQ_READ,
		RUST_SOCKET_WAKE_TEST_TRACE_SLEEPER_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_WAKE_SYNC_READ,
		RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_ENABLED_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_WQ_READ,
		RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_CALL,
		RUST_SOCKET_WAKE_TEST_TRACE_HAS_FASYNC_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_WAITDATA_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_KILL_IO,
		RUST_SOCKET_WAKE_TEST_TRACE_RCU_UNLOCK,
	};
	static const u32 error[] = {
		RUST_SOCKET_WAKE_TEST_TRACE_RCU_LOCK,
		RUST_SOCKET_WAKE_TEST_TRACE_WQ_READ,
		RUST_SOCKET_WAKE_TEST_TRACE_SLEEPER_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_WAKE_POLL_ERROR,
		RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_ENABLED_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_WQ_READ,
		RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_CALL,
		RUST_SOCKET_WAKE_TEST_TRACE_HAS_FASYNC_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_KILL_IO,
		RUST_SOCKET_WAKE_TEST_TRACE_RCU_UNLOCK,
	};
	struct socket_wake_test_fixture *fixture =
		socket_wake_test_fixture_new(test);

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	socket_wake_test_fixture_attach_waiter(fixture);
	socket_wake_test_fixture_enable_async(fixture);
	rust_socket_wake_test_reset();
	rust_socket_wake_test_scope(true);
	rust_socket_wake_test_capture(true);
	sock_def_readable(fixture->sk);
	rust_socket_wake_test_capture(false);
	socket_wake_test_check_trace(test, readable, ARRAY_SIZE(readable));

	rust_socket_wake_test_reset();
	rust_socket_wake_test_scope(true);
	rust_socket_wake_test_capture(true);
	sock_def_error_report(fixture->sk);
	rust_socket_wake_test_capture(false);
	socket_wake_test_check_trace(test, error, ARRAY_SIZE(error));
	socket_wake_test_fixture_remove_waiter(fixture);
}

static noinline_for_stack void
socket_wake_test_native_write_trace(struct kunit *test)
{
	static const u32 write_space[] = {
		RUST_SOCKET_WAKE_TEST_TRACE_RCU_LOCK,
		RUST_SOCKET_WAKE_TEST_TRACE_WRITEABLE_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_WQ_READ,
		RUST_SOCKET_WAKE_TEST_TRACE_SLEEPER_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_WAKE_SYNC_WRITE,
		RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_ENABLED_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_WQ_READ,
		RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_CALL,
		RUST_SOCKET_WAKE_TEST_TRACE_HAS_FASYNC_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_NOSPACE_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_KILL_IO,
		RUST_SOCKET_WAKE_TEST_TRACE_RCU_UNLOCK,
	};
	static const u32 wfree[] = {
		RUST_SOCKET_WAKE_TEST_TRACE_WRITEABLE_WMEM_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_AFTER_ATOMIC,
		RUST_SOCKET_WAKE_TEST_TRACE_WQ_READ,
		RUST_SOCKET_WAKE_TEST_TRACE_WQ_ACTIVE_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_WAKE_SYNC_WRITE,
		RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_ENABLED_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_WQ_READ,
		RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_CALL,
		RUST_SOCKET_WAKE_TEST_TRACE_HAS_FASYNC_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_NOSPACE_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_KILL_IO,
	};
	static const u32 sigurg[] = {
		RUST_SOCKET_WAKE_TEST_TRACE_SOCKET_FILE_CHECK,
		RUST_SOCKET_WAKE_TEST_TRACE_SEND_SIGURG,
	};
	struct socket_wake_test_fixture *fixture =
		socket_wake_test_fixture_new(test);

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	socket_wake_test_fixture_attach_waiter(fixture);
	socket_wake_test_fixture_enable_async(fixture);
	set_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags);
	rust_socket_wake_test_reset();
	rust_socket_wake_test_scope(true);
	rust_socket_wake_test_capture(true);
	sock_def_write_space(fixture->sk);
	rust_socket_wake_test_capture(false);
	socket_wake_test_check_trace(test, write_space,
				     ARRAY_SIZE(write_space));

	rust_socket_wake_test_reset();
	rust_socket_wake_test_scope(true);
	rust_socket_wake_test_capture(true);
	set_bit(SOCKWQ_ASYNC_NOSPACE, &fixture->wq->flags);
	rcu_read_lock();
	sock_def_write_space_wfree(fixture->sk, 0);
	rcu_read_unlock();
	rust_socket_wake_test_capture(false);
	socket_wake_test_check_trace(test, wfree, ARRAY_SIZE(wfree));

	KUNIT_ASSERT_EQ(test, 0,
			socket_wake_test_fixture_with_file(test, fixture));
	rust_socket_wake_test_reset();
	rust_socket_wake_test_scope(true);
	rust_socket_wake_test_capture(true);
	sk_send_sigurg(fixture->sk);
	rust_socket_wake_test_capture(false);
	socket_wake_test_check_trace(test, sigurg, ARRAY_SIZE(sigurg));
	socket_wake_test_fixture_remove_waiter(fixture);
}

#endif

static struct kunit_case socket_wake_test_cases[] = {
	KUNIT_CASE(socket_wake_test_callback_assignment),
	KUNIT_CASE(socket_wake_test_async_flags),
	KUNIT_CASE(socket_wake_test_default_wakeups),
	KUNIT_CASE(socket_wake_test_write_space_paths),
	KUNIT_CASE(socket_wake_test_signal_paths),
	KUNIT_CASE(socket_wake_test_concurrent),
#if defined(CONFIG_RUST_SOCKET_WAKE_STATE) && \
	defined(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)
	KUNIT_CASE(socket_wake_test_native_entries),
	KUNIT_CASE(socket_wake_test_native_failures),
	KUNIT_CASE(socket_wake_test_native_callback_trace),
	KUNIT_CASE(socket_wake_test_native_write_trace),
#endif
	{}
};

static struct kunit_suite socket_wake_test_suite = {
	.name = "socket_wake_state",
	.test_cases = socket_wake_test_cases,
};

kunit_test_suite(socket_wake_test_suite);
