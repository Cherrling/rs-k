// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/jiffies.h>
#include <linux/kernel.h>
#include <linux/kthread.h>
#include <linux/net.h>
#include <linux/netlink-port-state-rust.h>
#include <linux/netlink.h>
#include <linux/pid.h>
#include <linux/sched.h>
#include <linux/sched/signal.h>
#include <linux/slab.h>
#include <linux/socket.h>
#include <net/net_namespace.h>
#include <net/sock.h>

#define NETLINK_PORT_STATE_TEST_WORKERS 4
#define NETLINK_PORT_STATE_TEST_ROUNDS 16
#define NETLINK_PORT_STATE_TEST_TIMEOUT (20 * HZ)
#define NETLINK_PORT_STATE_TEST_BASE 0x70000000U

struct netlink_port_state_test_socket {
	struct socket *sock;
};

static void netlink_port_state_test_socket_destroy(void *data)
{
	struct netlink_port_state_test_socket *fixture = data;

	if (fixture->sock)
		sock_release(fixture->sock);
	kfree(fixture);
}

static struct netlink_port_state_test_socket *
netlink_port_state_test_socket_new(struct kunit *test)
{
	struct netlink_port_state_test_socket *fixture;
	int error;

	fixture = kzalloc_obj(*fixture, GFP_KERNEL);
	if (!fixture)
		return NULL;

	error = sock_create_kern(&init_net, AF_NETLINK, SOCK_RAW,
				 NETLINK_USERSOCK, &fixture->sock);
	if (error) {
		kfree(fixture);
		return NULL;
	}

	if (kunit_add_action_or_reset(
		    test, netlink_port_state_test_socket_destroy, fixture)) {
		kunit_err(test, "failed to register socket cleanup action\n");
		return NULL;
	}
	return fixture;
}

static void netlink_port_state_test_socket_release(
	struct netlink_port_state_test_socket *fixture)
{
	if (!fixture->sock)
		return;
	sock_release(fixture->sock);
	fixture->sock = NULL;
}

static void netlink_port_state_test_expect_err(struct kunit *test,
					       struct sock *sk, int error)
{
	KUNIT_EXPECT_TRUE(test, IS_ERR(sk));
	if (IS_ERR(sk))
		KUNIT_EXPECT_EQ(test, error, PTR_ERR(sk));
}

static struct sock *netlink_port_state_test_sock(
	const struct netlink_port_state_test_socket *fixture)
{
	return fixture->sock ? fixture->sock->sk : NULL;
}

static void netlink_port_state_test_plumbing(struct kunit *test)
{
	struct netlink_port_state_test_socket *first;
	struct netlink_port_state_test_socket *second;
	struct sock *sk;

	first = netlink_port_state_test_socket_new(test);
	KUNIT_ASSERT_NOT_NULL(test, first);
	second = netlink_port_state_test_socket_new(test);
	KUNIT_ASSERT_NOT_NULL(test, second);
	sk = netlink_port_state_test_sock(first);

	KUNIT_EXPECT_EQ(test, 0,
			netlink_port_state_test_insert(
				sk, NETLINK_PORT_STATE_TEST_BASE));
	KUNIT_EXPECT_EQ(test, NETLINK_PORT_STATE_TEST_BASE,
			netlink_port_state_test_portid(sk));
	KUNIT_EXPECT_TRUE(test, netlink_port_state_test_bound(sk));
	KUNIT_EXPECT_EQ(test, 2, netlink_port_state_test_refcount(sk));

	KUNIT_EXPECT_EQ(test, -EADDRINUSE,
			netlink_port_state_test_insert(
				netlink_port_state_test_sock(second),
				NETLINK_PORT_STATE_TEST_BASE));
	KUNIT_EXPECT_FALSE(test, netlink_port_state_test_bound(
					 netlink_port_state_test_sock(second)));
	KUNIT_EXPECT_EQ(test, 1,
			netlink_port_state_test_refcount(
				netlink_port_state_test_sock(second)));

	KUNIT_EXPECT_EQ(test, 0,
			netlink_port_state_test_insert(
				sk, NETLINK_PORT_STATE_TEST_BASE));
	KUNIT_EXPECT_EQ(test, -EBUSY,
			netlink_port_state_test_insert(
				sk, NETLINK_PORT_STATE_TEST_BASE + 1));
	KUNIT_EXPECT_EQ(test, NETLINK_PORT_STATE_TEST_BASE,
			netlink_port_state_test_portid(sk));

	netlink_port_state_test_remove(sk);
	KUNIT_EXPECT_EQ(test, 1, netlink_port_state_test_refcount(sk));
	KUNIT_EXPECT_PTR_EQ(
		test, NULL,
		netlink_port_state_test_lookup(&init_net, NETLINK_USERSOCK,
					       NETLINK_PORT_STATE_TEST_BASE));
	KUNIT_EXPECT_EQ(test, 0,
			netlink_port_state_test_insert(
				netlink_port_state_test_sock(second),
				NETLINK_PORT_STATE_TEST_BASE));
	netlink_port_state_test_remove(netlink_port_state_test_sock(second));
}

static void netlink_port_state_test_lookup_state(struct kunit *test)
{
	struct netlink_port_state_test_socket *fixture;
	struct sock *sk;
	struct sock *found;

	fixture = netlink_port_state_test_socket_new(test);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = netlink_port_state_test_sock(fixture);
	KUNIT_ASSERT_EQ(test, 0,
			netlink_port_state_test_insert(
				sk, NETLINK_PORT_STATE_TEST_BASE + 2));

	found = netlink_port_state_test_lookup(
		&init_net, NETLINK_USERSOCK, NETLINK_PORT_STATE_TEST_BASE + 2);
	KUNIT_EXPECT_PTR_EQ(test, sk, found);
	KUNIT_EXPECT_EQ(test, 3, netlink_port_state_test_refcount(sk));
	if (found)
		sock_put(found);
	KUNIT_EXPECT_EQ(test, 2, netlink_port_state_test_refcount(sk));

	KUNIT_EXPECT_PTR_EQ(test, NULL,
			    netlink_port_state_test_lookup(
				    &init_net, NETLINK_GENERIC,
				    NETLINK_PORT_STATE_TEST_BASE + 2));
	KUNIT_EXPECT_PTR_EQ(test, NULL,
			    netlink_port_state_test_lookup(
				    &init_net, NETLINK_USERSOCK,
				    NETLINK_PORT_STATE_TEST_BASE + 3));
	netlink_port_state_test_remove(sk);
}

static void netlink_port_state_test_destination_validation(struct kunit *test)
{
	struct netlink_port_state_test_socket *source;
	struct netlink_port_state_test_socket *dest;
	struct sock *source_sk;
	struct sock *dest_sk;
	struct sock *found;
	u32 source_port;
	u32 dest_port;

	source = netlink_port_state_test_socket_new(test);
	KUNIT_ASSERT_NOT_NULL(test, source);
	dest = netlink_port_state_test_socket_new(test);
	KUNIT_ASSERT_NOT_NULL(test, dest);
	source_sk = netlink_port_state_test_sock(source);
	dest_sk = netlink_port_state_test_sock(dest);
	source_port = NETLINK_PORT_STATE_TEST_BASE + 10;
	dest_port = NETLINK_PORT_STATE_TEST_BASE + 11;
	KUNIT_ASSERT_EQ(test, 0,
			netlink_port_state_test_insert(source_sk, source_port));
	KUNIT_ASSERT_EQ(test, 0,
			netlink_port_state_test_insert(dest_sk, dest_port));

	found = netlink_port_state_test_getsock(source_sk, dest_port);
	KUNIT_EXPECT_PTR_EQ(test, dest_sk, found);
	KUNIT_EXPECT_EQ(test, 3, netlink_port_state_test_refcount(dest_sk));
	if (found)
		sock_put(found);

	netlink_port_state_test_set_connected(dest_sk, source_port + 1);
	found = netlink_port_state_test_getsock(source_sk, dest_port);
	netlink_port_state_test_expect_err(test, found, -ECONNREFUSED);
	KUNIT_EXPECT_EQ(test, 2, netlink_port_state_test_refcount(dest_sk));

	netlink_port_state_test_set_connected(dest_sk, source_port);
	found = netlink_port_state_test_getsock(source_sk, dest_port);
	KUNIT_EXPECT_PTR_EQ(test, dest_sk, found);
	if (found)
		sock_put(found);

	netlink_port_state_test_expect_err(
		test, netlink_port_state_test_getsock(source_sk, dest_port + 1),
		-ECONNREFUSED);
	netlink_port_state_test_remove(source_sk);
	netlink_port_state_test_remove(dest_sk);
}

static void netlink_port_state_test_remove_accounting(struct kunit *test)
{
	struct netlink_port_state_test_socket *fixture;
	struct sock *sk;
	u32 baseline;
	u32 active;
	int generic_before;

	fixture = netlink_port_state_test_socket_new(test);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = netlink_port_state_test_sock(fixture);
	KUNIT_ASSERT_EQ(test, 0,
			netlink_port_state_test_insert(
				sk, NETLINK_PORT_STATE_TEST_BASE + 20));

	baseline = netlink_port_state_test_listener_mask(NETLINK_USERSOCK, 0);
	KUNIT_ASSERT_TRUE(
		test, netlink_port_state_test_enable_subscription(sk, BIT(31)));
	active = netlink_port_state_test_listener_mask(NETLINK_USERSOCK, 0);
	KUNIT_EXPECT_TRUE(test, active & BIT(31));
	KUNIT_EXPECT_EQ(test, 1, netlink_port_state_test_subscriptions(sk));
	netlink_port_state_test_remove(sk);
	KUNIT_EXPECT_PTR_EQ(test, NULL,
			    netlink_port_state_test_lookup(
				    &init_net, NETLINK_USERSOCK,
				    NETLINK_PORT_STATE_TEST_BASE + 20));
	KUNIT_EXPECT_EQ(test, baseline,
			netlink_port_state_test_listener_mask(NETLINK_USERSOCK,
							      0));
	netlink_port_state_test_socket_release(fixture);
	netlink_port_state_test_drain_rcu();

	fixture = netlink_port_state_test_socket_new(test);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = netlink_port_state_test_sock(fixture);
	netlink_port_state_test_set_protocol(sk, NETLINK_GENERIC);
	KUNIT_ASSERT_EQ(test, 0,
			netlink_port_state_test_insert(
				sk, NETLINK_PORT_STATE_TEST_BASE + 21));
	generic_before = netlink_port_state_test_generic_count();
	netlink_port_state_test_socket_release(fixture);
	netlink_port_state_test_drain_rcu();
	KUNIT_EXPECT_EQ(test, generic_before,
			netlink_port_state_test_generic_count());
	KUNIT_EXPECT_PTR_EQ(test, NULL,
			    netlink_port_state_test_lookup(
				    &init_net, NETLINK_GENERIC,
				    NETLINK_PORT_STATE_TEST_BASE + 21));
}

static void netlink_port_state_test_automatic_binding(struct kunit *test)
{
	struct netlink_port_state_test_socket *fixture;
	struct socket *sock;
	struct sock *sk;
	struct sock *owner;
	u32 current_port;
	u32 selected;

	current_port = (u32)task_tgid_vnr(current);

	fixture = netlink_port_state_test_socket_new(test);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sock = fixture->sock;
	sk = netlink_port_state_test_sock(fixture);
	KUNIT_EXPECT_EQ(test, 0, netlink_port_state_test_autobind(sock));
	KUNIT_EXPECT_EQ(test, current_port, netlink_port_state_test_portid(sk));
	KUNIT_EXPECT_TRUE(test, netlink_port_state_test_bound(sk));
	KUNIT_EXPECT_EQ(test, 0,
			netlink_port_state_test_insert(sk, current_port));
	KUNIT_EXPECT_EQ(test, current_port, netlink_port_state_test_portid(sk));
	netlink_port_state_test_remove(sk);
	netlink_port_state_test_socket_release(fixture);
	netlink_port_state_test_drain_rcu();

	fixture = netlink_port_state_test_socket_new(test);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	owner = netlink_port_state_test_sock(fixture);
	KUNIT_ASSERT_EQ(test, 0,
			netlink_port_state_test_insert(owner, current_port));

	{
		struct netlink_port_state_test_socket *other;

		other = netlink_port_state_test_socket_new(test);
		KUNIT_ASSERT_NOT_NULL(test, other);
		sk = netlink_port_state_test_sock(other);
		KUNIT_EXPECT_EQ(test, 0,
				netlink_port_state_test_autobind(other->sock));
		selected = netlink_port_state_test_portid(sk);
		KUNIT_EXPECT_TRUE(test, (s32)selected <= -4097);
		KUNIT_EXPECT_TRUE(test, netlink_port_state_test_bound(sk));
		netlink_port_state_test_remove(sk);
	}
	netlink_port_state_test_remove(owner);
}

struct netlink_port_state_test_worker {
	struct completion ready;
	struct completion go;
	struct completion done;
	atomic_t errors;
	unsigned int index;
	unsigned int rounds;
};

static int netlink_port_state_test_worker(void *arg)
{
	struct netlink_port_state_test_worker *worker = arg;
	unsigned int round;
	int error = 0;

	complete(&worker->ready);
	wait_for_completion(&worker->go);
	for (round = 0; round < worker->rounds; round++) {
		struct socket *socket;
		struct sock *sk;
		struct sock *found;
		u32 portid;

		error = sock_create_kern(&init_net, AF_NETLINK, SOCK_RAW,
					 NETLINK_USERSOCK, &socket);
		if (error)
			break;
		sk = socket->sk;
		portid = NETLINK_PORT_STATE_TEST_BASE + 0x1000 +
			 worker->index * 0x1000 + round;
		error = netlink_port_state_test_insert(sk, portid);
		if (!error) {
			found = netlink_port_state_test_lookup(
				&init_net, NETLINK_USERSOCK, portid);
			if (!found || found != sk)
				error = -EINVAL;
			if (found)
				sock_put(found);
		}
		if (!error)
			netlink_port_state_test_remove(sk);
		sock_release(socket);
		if (error)
			break;
	}
	if (error)
		atomic_set(&worker->errors, error);
	complete(&worker->done);
	return 0;
}

static void netlink_port_state_test_concurrency(struct kunit *test)
{
	struct netlink_port_state_test_worker
		workers[NETLINK_PORT_STATE_TEST_WORKERS];
	struct task_struct *tasks[NETLINK_PORT_STATE_TEST_WORKERS];
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < NETLINK_PORT_STATE_TEST_WORKERS)
		kunit_skip(test, "requires at least four online CPUs");

	for (index = 0; index < NETLINK_PORT_STATE_TEST_WORKERS; index++) {
		init_completion(&workers[index].ready);
		init_completion(&workers[index].go);
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].index = index;
		workers[index].rounds = NETLINK_PORT_STATE_TEST_ROUNDS;
		tasks[index] = kthread_run(netlink_port_state_test_worker,
					   &workers[index], "netlink-port-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < NETLINK_PORT_STATE_TEST_WORKERS; index++)
		KUNIT_ASSERT_TRUE(test,
				  wait_for_completion_timeout(
					  &workers[index].ready,
					  NETLINK_PORT_STATE_TEST_TIMEOUT));
	for (index = 0; index < NETLINK_PORT_STATE_TEST_WORKERS; index++)
		complete(&workers[index].go);
	for (index = 0; index < NETLINK_PORT_STATE_TEST_WORKERS; index++)
		if (!wait_for_completion_timeout(
			    &workers[index].done,
			    NETLINK_PORT_STATE_TEST_TIMEOUT))
			timed_out = true;
	for (index = 0; index < NETLINK_PORT_STATE_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	netlink_port_state_test_drain_rcu();
}

#ifdef CONFIG_RUST_NETLINK_PORT_STATE

static void netlink_port_state_test_direct_entries(struct kunit *test)
{
	struct netlink_port_state_test_socket *first;
	struct netlink_port_state_test_socket *second;
	struct netlink_port_state_test_socket *third;
	struct sock *first_sk;
	struct sock *second_sk;
	struct sock *found;
	unsigned int stage;

	rust_netlink_port_state_test_reset();
	first = netlink_port_state_test_socket_new(test);
	KUNIT_ASSERT_NOT_NULL(test, first);
	second = netlink_port_state_test_socket_new(test);
	KUNIT_ASSERT_NOT_NULL(test, second);
	third = netlink_port_state_test_socket_new(test);
	KUNIT_ASSERT_NOT_NULL(test, third);
	first_sk = netlink_port_state_test_sock(first);
	second_sk = netlink_port_state_test_sock(second);

	KUNIT_EXPECT_EQ(test, 0,
			netlink_port_state_test_insert(
				first_sk, NETLINK_PORT_STATE_TEST_BASE + 40));
	found = netlink_port_state_test_lookup(
		&init_net, NETLINK_USERSOCK, NETLINK_PORT_STATE_TEST_BASE + 40);
	KUNIT_EXPECT_PTR_EQ(test, first_sk, found);
	if (found)
		sock_put(found);
	KUNIT_EXPECT_EQ(test, 0,
			netlink_port_state_test_insert(
				second_sk, NETLINK_PORT_STATE_TEST_BASE + 41));
	found = netlink_port_state_test_getsock(
		first_sk, NETLINK_PORT_STATE_TEST_BASE + 41);
	KUNIT_EXPECT_PTR_EQ(test, second_sk, found);
	if (found)
		sock_put(found);
	KUNIT_EXPECT_EQ(test, 0, netlink_port_state_test_autobind(third->sock));
	netlink_port_state_test_remove(second_sk);
	netlink_port_state_test_remove(first_sk);
	netlink_port_state_test_remove(netlink_port_state_test_sock(third));

	for (stage = 0; stage < NETLINK_PORT_STATE_TEST_STAGE_COUNT; stage++)
		KUNIT_EXPECT_GE(test, rust_netlink_port_state_test_count(stage),
				1);
	KUNIT_EXPECT_EQ(test, 0, rust_netlink_port_state_test_failure_count());

	rust_netlink_port_state_test_reset();
	KUNIT_EXPECT_EQ(test, -EINVAL,
			rust_netlink_port_state_test_simulate_failure(
				NETLINK_PORT_STATE_TEST_LOOKUP_ENTRY));
	rust_netlink_port_state_test_fail_next(
		NETLINK_PORT_STATE_TEST_LOOKUP_ENTRY);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			rust_netlink_port_state_test_simulate_failure(
				NETLINK_PORT_STATE_TEST_LOOKUP_ENTRY));
	KUNIT_EXPECT_EQ(test, 1, rust_netlink_port_state_test_failure_count());
	rust_netlink_port_state_test_reset();
}

static noinline void netlink_port_state_test_failures_0_3(struct kunit *test,
							  unsigned int stage)
{
	struct netlink_port_state_test_socket *first;
	struct netlink_port_state_test_socket *second;
	struct sock *first_sk;
	struct sock *second_sk;
	struct sock *found;
	int error;

	switch (stage) {
	case NETLINK_PORT_STATE_TEST_LOOKUP_ENTRY:
		first = netlink_port_state_test_socket_new(test);
		KUNIT_EXPECT_NOT_NULL(test, first);
		if (!first)
			break;
		first_sk = netlink_port_state_test_sock(first);
		KUNIT_EXPECT_EQ(test, 0,
				netlink_port_state_test_insert(
					first_sk,
					NETLINK_PORT_STATE_TEST_BASE + 50));
		found = netlink_port_state_test_lookup(
			&init_net, NETLINK_USERSOCK,
			NETLINK_PORT_STATE_TEST_BASE + 50);
		KUNIT_EXPECT_PTR_EQ(test, NULL, found);
		found = netlink_port_state_test_lookup(
			&init_net, NETLINK_USERSOCK,
			NETLINK_PORT_STATE_TEST_BASE + 50);
		KUNIT_EXPECT_PTR_EQ(test, first_sk, found);
		if (found)
			sock_put(found);
		netlink_port_state_test_remove(first_sk);
		break;
	case NETLINK_PORT_STATE_TEST_INSERT_ENTRY:
		first = netlink_port_state_test_socket_new(test);
		KUNIT_EXPECT_NOT_NULL(test, first);
		if (!first)
			break;
		first_sk = netlink_port_state_test_sock(first);
		error = netlink_port_state_test_insert(
			first_sk, NETLINK_PORT_STATE_TEST_BASE + 51);
		KUNIT_EXPECT_EQ(test, -ENOMEM, error);
		KUNIT_EXPECT_EQ(test, 1,
				netlink_port_state_test_refcount(first_sk));
		KUNIT_EXPECT_FALSE(test,
				   netlink_port_state_test_bound(first_sk));
		KUNIT_EXPECT_EQ(test, 0,
				netlink_port_state_test_insert(
					first_sk,
					NETLINK_PORT_STATE_TEST_BASE + 51));
		netlink_port_state_test_remove(first_sk);
		break;
	case NETLINK_PORT_STATE_TEST_GETSOCK_ENTRY:
		first = netlink_port_state_test_socket_new(test);
		KUNIT_EXPECT_NOT_NULL(test, first);
		second = netlink_port_state_test_socket_new(test);
		KUNIT_EXPECT_NOT_NULL(test, second);
		if (!first || !second)
			break;
		first_sk = netlink_port_state_test_sock(first);
		second_sk = netlink_port_state_test_sock(second);
		KUNIT_EXPECT_EQ(test, 0,
				netlink_port_state_test_insert(
					first_sk,
					NETLINK_PORT_STATE_TEST_BASE + 52));
		KUNIT_EXPECT_EQ(test, 0,
				netlink_port_state_test_insert(
					second_sk,
					NETLINK_PORT_STATE_TEST_BASE + 53));
		found = netlink_port_state_test_getsock(
			first_sk, NETLINK_PORT_STATE_TEST_BASE + 53);
		netlink_port_state_test_expect_err(test, found, -ENOMEM);
		KUNIT_EXPECT_EQ(test, 2,
				netlink_port_state_test_refcount(second_sk));
		found = netlink_port_state_test_getsock(
			first_sk, NETLINK_PORT_STATE_TEST_BASE + 53);
		KUNIT_EXPECT_PTR_EQ(test, second_sk, found);
		if (found)
			sock_put(found);
		netlink_port_state_test_remove(first_sk);
		netlink_port_state_test_remove(second_sk);
		break;
	case NETLINK_PORT_STATE_TEST_AUTOBIND_ENTRY:
		first = netlink_port_state_test_socket_new(test);
		KUNIT_EXPECT_NOT_NULL(test, first);
		if (!first)
			break;
		first_sk = netlink_port_state_test_sock(first);
		error = netlink_port_state_test_autobind(first->sock);
		KUNIT_EXPECT_EQ(test, -ENOMEM, error);
		KUNIT_EXPECT_EQ(test, 0,
				netlink_port_state_test_portid(first_sk));
		KUNIT_EXPECT_FALSE(test,
				   netlink_port_state_test_bound(first_sk));
		KUNIT_EXPECT_EQ(test, 0,
				netlink_port_state_test_autobind(first->sock));
		netlink_port_state_test_remove(first_sk);
		break;
	}
}

static noinline void netlink_port_state_test_failures_4_7(struct kunit *test,
							  unsigned int stage)
{
	struct netlink_port_state_test_socket *first;
	struct sock *first_sk;
	struct sock *found;

	first = netlink_port_state_test_socket_new(test);
	KUNIT_EXPECT_NOT_NULL(test, first);
	if (!first)
		return;
	first_sk = netlink_port_state_test_sock(first);
	KUNIT_EXPECT_EQ(test, 0,
			netlink_port_state_test_insert(
				first_sk, NETLINK_PORT_STATE_TEST_BASE + 60));

	switch (stage) {
	case NETLINK_PORT_STATE_TEST_REMOVE_ENTRY:
		netlink_port_state_test_remove(first_sk);
		found = netlink_port_state_test_lookup(
			&init_net, NETLINK_USERSOCK,
			NETLINK_PORT_STATE_TEST_BASE + 60);
		KUNIT_EXPECT_PTR_EQ(test, first_sk, found);
		if (found)
			sock_put(found);
		netlink_port_state_test_remove(first_sk);
		KUNIT_EXPECT_PTR_EQ(test, NULL,
				    netlink_port_state_test_lookup(
					    &init_net, NETLINK_USERSOCK,
					    NETLINK_PORT_STATE_TEST_BASE + 60));
		break;
	case NETLINK_PORT_STATE_TEST_LOOKUP_RCU:
	case NETLINK_PORT_STATE_TEST_LOOKUP_FOUND:
	case NETLINK_PORT_STATE_TEST_LOOKUP_HELD:
		found = netlink_port_state_test_lookup(
			&init_net, NETLINK_USERSOCK,
			NETLINK_PORT_STATE_TEST_BASE + 60);
		KUNIT_EXPECT_PTR_EQ(test, NULL, found);
		KUNIT_EXPECT_EQ(test, 2,
				netlink_port_state_test_refcount(first_sk));
		found = netlink_port_state_test_lookup(
			&init_net, NETLINK_USERSOCK,
			NETLINK_PORT_STATE_TEST_BASE + 60);
		KUNIT_EXPECT_PTR_EQ(test, first_sk, found);
		if (found)
			sock_put(found);
		netlink_port_state_test_remove(first_sk);
		break;
	}
}

static noinline void netlink_port_state_test_failures_8_11(struct kunit *test,
							   unsigned int stage)
{
	struct netlink_port_state_test_socket *fixture;
	struct sock *sk;
	u32 baseline = 0;
	int error;

	fixture = netlink_port_state_test_socket_new(test);
	KUNIT_EXPECT_NOT_NULL(test, fixture);
	if (!fixture)
		return;
	sk = netlink_port_state_test_sock(fixture);

	switch (stage) {
	case NETLINK_PORT_STATE_TEST_INSERT_LOCKED:
	case NETLINK_PORT_STATE_TEST_INSERT_HELD:
	case NETLINK_PORT_STATE_TEST_INSERT_HASHED:
		error = netlink_port_state_test_insert(
			sk, NETLINK_PORT_STATE_TEST_BASE + 70);
		KUNIT_EXPECT_EQ(test, -ENOMEM, error);
		KUNIT_EXPECT_EQ(test, 1, netlink_port_state_test_refcount(sk));
		KUNIT_EXPECT_FALSE(test, netlink_port_state_test_bound(sk));
		KUNIT_EXPECT_PTR_EQ(test, NULL,
				    netlink_port_state_test_lookup(
					    &init_net, NETLINK_USERSOCK,
					    NETLINK_PORT_STATE_TEST_BASE + 70));
		KUNIT_EXPECT_EQ(test, 0,
				netlink_port_state_test_insert(
					sk, NETLINK_PORT_STATE_TEST_BASE + 70));
		netlink_port_state_test_remove(sk);
		break;
	case NETLINK_PORT_STATE_TEST_REMOVE_HASHED:
		KUNIT_EXPECT_EQ(test, 0,
				netlink_port_state_test_insert(
					sk, NETLINK_PORT_STATE_TEST_BASE + 71));
		baseline = netlink_port_state_test_listener_mask(
			NETLINK_USERSOCK, 0);
		KUNIT_EXPECT_TRUE(test,
				  netlink_port_state_test_enable_subscription(
					  sk, BIT(30)));
		KUNIT_EXPECT_TRUE(test, netlink_port_state_test_listener_mask(
						NETLINK_USERSOCK, 0) &
						BIT(30));
		netlink_port_state_test_remove(sk);
		KUNIT_EXPECT_PTR_EQ(test, NULL,
				    netlink_port_state_test_lookup(
					    &init_net, NETLINK_USERSOCK,
					    NETLINK_PORT_STATE_TEST_BASE + 71));
		KUNIT_EXPECT_EQ(test, 1, netlink_port_state_test_refcount(sk));
		KUNIT_EXPECT_TRUE(test, netlink_port_state_test_listener_mask(
						NETLINK_USERSOCK, 0) &
						BIT(30));
		netlink_port_state_test_remove(sk);
		KUNIT_EXPECT_EQ(test, baseline,
				netlink_port_state_test_listener_mask(
					NETLINK_USERSOCK, 0));
		break;
	}
}

static noinline void netlink_port_state_test_failures_12_15(struct kunit *test,
							    unsigned int stage)
{
	struct netlink_port_state_test_socket *first;
	struct netlink_port_state_test_socket *second;
	struct sock *first_sk;
	struct sock *second_sk;
	struct sock *found;
	int error;

	first = netlink_port_state_test_socket_new(test);
	KUNIT_EXPECT_NOT_NULL(test, first);
	if (!first)
		return;
	first_sk = netlink_port_state_test_sock(first);

	if (stage == NETLINK_PORT_STATE_TEST_AUTOBIND_PROBE ||
	    stage == NETLINK_PORT_STATE_TEST_AUTOBIND_INSERT) {
		error = netlink_port_state_test_autobind(first->sock);
		KUNIT_EXPECT_EQ(test, -ENOMEM, error);
		KUNIT_EXPECT_EQ(test, 0,
				netlink_port_state_test_portid(first_sk));
		KUNIT_EXPECT_FALSE(test,
				   netlink_port_state_test_bound(first_sk));
		KUNIT_EXPECT_EQ(test, 0,
				netlink_port_state_test_autobind(first->sock));
		netlink_port_state_test_remove(first_sk);
		return;
	}

	second = netlink_port_state_test_socket_new(test);
	KUNIT_EXPECT_NOT_NULL(test, second);
	if (!second)
		return;
	second_sk = netlink_port_state_test_sock(second);
	KUNIT_EXPECT_EQ(test, 0,
			netlink_port_state_test_insert(
				first_sk, NETLINK_PORT_STATE_TEST_BASE + 80));
	KUNIT_EXPECT_EQ(test, 0,
			netlink_port_state_test_insert(
				second_sk, NETLINK_PORT_STATE_TEST_BASE + 81));
	netlink_port_state_test_set_connected(
		second_sk, NETLINK_PORT_STATE_TEST_BASE + 80);

	found = netlink_port_state_test_getsock(
		first_sk, NETLINK_PORT_STATE_TEST_BASE + 81);
	netlink_port_state_test_expect_err(test, found, -ENOMEM);
	KUNIT_EXPECT_EQ(test, 2, netlink_port_state_test_refcount(second_sk));
	found = netlink_port_state_test_getsock(
		first_sk, NETLINK_PORT_STATE_TEST_BASE + 81);
	KUNIT_EXPECT_PTR_EQ(test, second_sk, found);
	if (found)
		sock_put(found);
	netlink_port_state_test_remove(first_sk);
	netlink_port_state_test_remove(second_sk);
}

static void netlink_port_state_test_failure_rollback(struct kunit *test)
{
	unsigned int stage;

	for (stage = 0; stage < NETLINK_PORT_STATE_TEST_STAGE_COUNT; stage++) {
		rust_netlink_port_state_test_reset();
		rust_netlink_port_state_test_fail_next(stage);

		if (stage < 4)
			netlink_port_state_test_failures_0_3(test, stage);
		else if (stage < 8)
			netlink_port_state_test_failures_4_7(test, stage);
		else if (stage < 12)
			netlink_port_state_test_failures_8_11(test, stage);
		else
			netlink_port_state_test_failures_12_15(test, stage);

		KUNIT_EXPECT_EQ(test, 1,
				rust_netlink_port_state_test_failure_count());
		KUNIT_EXPECT_GE(test, rust_netlink_port_state_test_count(stage),
				1);
		netlink_port_state_test_drain_rcu();
	}
	rust_netlink_port_state_test_reset();
}

#endif /* CONFIG_RUST_NETLINK_PORT_STATE */

static struct kunit_case netlink_port_state_test_cases[] = {
	KUNIT_CASE(netlink_port_state_test_plumbing),
	KUNIT_CASE(netlink_port_state_test_lookup_state),
	KUNIT_CASE(netlink_port_state_test_destination_validation),
	KUNIT_CASE(netlink_port_state_test_remove_accounting),
	KUNIT_CASE(netlink_port_state_test_automatic_binding),
	KUNIT_CASE(netlink_port_state_test_concurrency),
#ifdef CONFIG_RUST_NETLINK_PORT_STATE
	KUNIT_CASE(netlink_port_state_test_direct_entries),
	KUNIT_CASE(netlink_port_state_test_failure_rollback),
#endif
	{}
};

static int netlink_port_state_test_suite_init(struct kunit_suite *suite)
{
	netlink_port_state_test_drain_rcu();
	return 0;
}

static void netlink_port_state_test_suite_exit(struct kunit_suite *suite)
{
	netlink_port_state_test_drain_rcu();
}

static struct kunit_suite netlink_port_state_test_suite = {
	.name = "netlink_port_state",
	.suite_init = netlink_port_state_test_suite_init,
	.suite_exit = netlink_port_state_test_suite_exit,
	.test_cases = netlink_port_state_test_cases,
};

kunit_test_suite(netlink_port_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for native netlink port state");
MODULE_LICENSE("GPL");
