// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/ipv6-transport-state-rust.h>
#include <linux/jiffies.h>
#include <linux/rcupdate.h>
#include <linux/slab.h>
#include <linux/workqueue.h>
#include <net/protocol.h>

#define IPV6_TRANSPORT_TEST_WORKERS 4
#define IPV6_TRANSPORT_TEST_TIMEOUT_MS 30000

struct ipv6_transport_test {
	unsigned int protocol_slot;
	unsigned int offload_slot;
};

struct ipv6_transport_worker {
	struct work_struct work;
	struct completion start;
	struct completion done;
	unsigned int protocol;
	int result;
};

struct ipv6_protocol_worker {
	struct ipv6_transport_worker base;
	struct inet6_protocol protocol;
};

struct ipv6_offload_worker {
	struct ipv6_transport_worker base;
	struct net_offload offload;
};

static const struct inet6_protocol *test_protocol(unsigned int protocol)
{
	return rcu_dereference_raw(inet6_protos[protocol]);
}

static const struct net_offload *test_offload(unsigned int protocol)
{
	return rcu_dereference_raw(inet6_offloads[protocol]);
}

static unsigned int test_find_protocol_slot(void)
{
	int protocol;

	for (protocol = MAX_INET_PROTOS - 1; protocol >= 0; protocol--)
		if (!test_protocol(protocol))
			return protocol;

	return MAX_INET_PROTOS;
}

static unsigned int test_find_offload_slot(void)
{
	int protocol;

	for (protocol = MAX_INET_PROTOS - 1; protocol >= 0; protocol--)
		if (!test_offload(protocol))
			return protocol;

	return MAX_INET_PROTOS;
}

static int test_init_slots(struct kunit *test,
			   struct ipv6_transport_test *slots)
{
	slots->protocol_slot = test_find_protocol_slot();
	slots->offload_slot = test_find_offload_slot();
	KUNIT_ASSERT_LT(test, slots->protocol_slot, MAX_INET_PROTOS);
	KUNIT_ASSERT_LT(test, slots->offload_slot, MAX_INET_PROTOS);
	return 0;
}

static void ipv6_protocol_test_lifecycle(struct kunit *test)
{
	struct ipv6_transport_test slots;
	struct inet6_protocol first = {};
	struct inet6_protocol second = {};
	unsigned int protocol;

	KUNIT_ASSERT_EQ(test, 0, test_init_slots(test, &slots));
	protocol = slots.protocol_slot;
	KUNIT_EXPECT_EQ(test, 0, inet6_add_protocol(&first, protocol));
	KUNIT_EXPECT_EQ(test, -1, inet6_add_protocol(&second, protocol));
	KUNIT_EXPECT_PTR_EQ(test, &first, test_protocol(protocol));
	KUNIT_EXPECT_EQ(test, -1, inet6_del_protocol(&second, protocol));
	KUNIT_EXPECT_PTR_EQ(test, &first, test_protocol(protocol));
	KUNIT_EXPECT_EQ(test, 0, inet6_del_protocol(&first, protocol));
	KUNIT_EXPECT_NULL(test, test_protocol(protocol));
	KUNIT_EXPECT_EQ(test, -1, inet6_del_protocol(&first, protocol));
	KUNIT_EXPECT_EQ(test, 0, inet6_add_protocol(&first, protocol));
	KUNIT_EXPECT_EQ(test, 0, inet6_del_protocol(&first, protocol));
}

static void ipv6_offload_test_lifecycle(struct kunit *test)
{
	struct ipv6_transport_test slots;
	struct net_offload first = {};
	struct net_offload second = {};
	unsigned int protocol;

	KUNIT_ASSERT_EQ(test, 0, test_init_slots(test, &slots));
	protocol = slots.offload_slot;
	KUNIT_EXPECT_EQ(test, 0, inet6_add_offload(&first, protocol));
	KUNIT_EXPECT_EQ(test, -1, inet6_add_offload(&second, protocol));
	KUNIT_EXPECT_PTR_EQ(test, &first, test_offload(protocol));
	KUNIT_EXPECT_EQ(test, -1, inet6_del_offload(&second, protocol));
	KUNIT_EXPECT_PTR_EQ(test, &first, test_offload(protocol));
	KUNIT_EXPECT_EQ(test, 0, inet6_del_offload(&first, protocol));
	KUNIT_EXPECT_NULL(test, test_offload(protocol));
	KUNIT_EXPECT_EQ(test, -1, inet6_del_offload(&first, protocol));
	KUNIT_EXPECT_EQ(test, 0, inet6_add_offload(&first, protocol));
	KUNIT_EXPECT_EQ(test, 0, inet6_del_offload(&first, protocol));
}

#ifdef CONFIG_RUST_IPV6_TRANSPORT_STATE
static void ipv6_transport_test_failure_recovery(struct kunit *test)
{
	struct ipv6_transport_test slots;
	struct inet6_protocol protocol = {};
	struct net_offload offload = {};
	unsigned int stage;

	KUNIT_ASSERT_EQ(test, 0, test_init_slots(test, &slots));
	rust_ipv6_transport_state_test_reset();

	stage = RUST_IPV6_TRANSPORT_STATE_TEST_FAIL_ADD_PROTOCOL;
	rust_ipv6_transport_state_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -EIO,
			inet6_add_protocol(&protocol, slots.protocol_slot));
	KUNIT_EXPECT_NULL(test, test_protocol(slots.protocol_slot));
	KUNIT_EXPECT_EQ(test, 1,
			rust_ipv6_transport_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0,
			inet6_add_protocol(&protocol, slots.protocol_slot));
	KUNIT_EXPECT_EQ(test, 0,
			inet6_del_protocol(&protocol, slots.protocol_slot));

	stage = RUST_IPV6_TRANSPORT_STATE_TEST_FAIL_ADD_OFFLOAD;
	rust_ipv6_transport_state_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -EIO,
			inet6_add_offload(&offload, slots.offload_slot));
	KUNIT_EXPECT_NULL(test, test_offload(slots.offload_slot));
	KUNIT_EXPECT_EQ(test, 2,
			rust_ipv6_transport_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0,
			inet6_add_offload(&offload, slots.offload_slot));
	KUNIT_EXPECT_EQ(test, 0,
			inet6_del_offload(&offload, slots.offload_slot));
	rust_ipv6_transport_state_test_reset();
}
#endif

static void ipv6_protocol_worker(struct work_struct *work)
{
	struct ipv6_protocol_worker *worker =
		container_of(work, struct ipv6_protocol_worker, base.work);

	wait_for_completion(&worker->base.start);
	worker->base.result =
		inet6_add_protocol(&worker->protocol, worker->base.protocol);
	complete(&worker->base.done);
}

static void ipv6_transport_test_concurrent_protocol(struct kunit *test)
{
	struct ipv6_protocol_worker *workers;
	struct ipv6_transport_test slots;
	unsigned int winners = 0;
	unsigned int index;

	KUNIT_ASSERT_EQ(test, 0, test_init_slots(test, &slots));
	workers = kunit_kcalloc(test, IPV6_TRANSPORT_TEST_WORKERS,
				sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	if (!IS_ENABLED(CONFIG_SMP)) {
		kunit_skip(test, "requires SMP worker concurrency");
		return;
	}

	for (index = 0; index < IPV6_TRANSPORT_TEST_WORKERS; index++) {
		workers[index].base.protocol = slots.protocol_slot;
		init_completion(&workers[index].base.start);
		init_completion(&workers[index].base.done);
		INIT_WORK(&workers[index].base.work, ipv6_protocol_worker);
		queue_work(system_dfl_wq, &workers[index].base.work);
	}

	for (index = 0; index < IPV6_TRANSPORT_TEST_WORKERS; index++)
		complete(&workers[index].base.start);
	for (index = 0; index < IPV6_TRANSPORT_TEST_WORKERS; index++) {
		struct completion *done = &workers[index].base.done;
		unsigned long timeout =
			msecs_to_jiffies(IPV6_TRANSPORT_TEST_TIMEOUT_MS);
		long completed;

		completed = wait_for_completion_timeout(done, timeout);
		KUNIT_ASSERT_TRUE(test, completed);
		KUNIT_EXPECT_TRUE(test,
				  workers[index].base.result == 0 ||
					  workers[index].base.result == -1);
		if (!workers[index].base.result)
			winners++;
	}

	KUNIT_EXPECT_EQ(test, 1, winners);
	for (index = 0; index < IPV6_TRANSPORT_TEST_WORKERS; index++)
		if (test_protocol(slots.protocol_slot) ==
		    &workers[index].protocol) {
			int result;

			result = inet6_del_protocol(&workers[index].protocol,
						    slots.protocol_slot);
			KUNIT_EXPECT_EQ(test, 0, result);
			break;
		}
}

static void ipv6_offload_worker(struct work_struct *work)
{
	struct ipv6_offload_worker *worker =
		container_of(work, struct ipv6_offload_worker, base.work);

	wait_for_completion(&worker->base.start);
	worker->base.result =
		inet6_add_offload(&worker->offload, worker->base.protocol);
	complete(&worker->base.done);
}

static void ipv6_transport_test_concurrent_offload(struct kunit *test)
{
	struct ipv6_offload_worker *workers;
	struct ipv6_transport_test slots;
	unsigned int winners = 0;
	unsigned int index;

	KUNIT_ASSERT_EQ(test, 0, test_init_slots(test, &slots));
	workers = kunit_kcalloc(test, IPV6_TRANSPORT_TEST_WORKERS,
				sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	if (!IS_ENABLED(CONFIG_SMP)) {
		kunit_skip(test, "requires SMP worker concurrency");
		return;
	}

	for (index = 0; index < IPV6_TRANSPORT_TEST_WORKERS; index++) {
		workers[index].base.protocol = slots.offload_slot;
		init_completion(&workers[index].base.start);
		init_completion(&workers[index].base.done);
		INIT_WORK(&workers[index].base.work, ipv6_offload_worker);
		queue_work(system_dfl_wq, &workers[index].base.work);
	}

	for (index = 0; index < IPV6_TRANSPORT_TEST_WORKERS; index++)
		complete(&workers[index].base.start);
	for (index = 0; index < IPV6_TRANSPORT_TEST_WORKERS; index++) {
		struct completion *done = &workers[index].base.done;
		unsigned long timeout =
			msecs_to_jiffies(IPV6_TRANSPORT_TEST_TIMEOUT_MS);
		long completed;

		completed = wait_for_completion_timeout(done, timeout);
		KUNIT_ASSERT_TRUE(test, completed);
		KUNIT_EXPECT_TRUE(test,
				  workers[index].base.result == 0 ||
					  workers[index].base.result == -1);
		if (!workers[index].base.result)
			winners++;
	}

	KUNIT_EXPECT_EQ(test, 1, winners);
	for (index = 0; index < IPV6_TRANSPORT_TEST_WORKERS; index++)
		if (test_offload(slots.offload_slot) ==
		    &workers[index].offload) {
			int result;

			result = inet6_del_offload(&workers[index].offload,
						   slots.offload_slot);
			KUNIT_EXPECT_EQ(test, 0, result);
			break;
		}
}

static struct kunit_case ipv6_transport_state_test_cases[] = {
	KUNIT_CASE(ipv6_protocol_test_lifecycle),
	KUNIT_CASE(ipv6_offload_test_lifecycle),
#ifdef CONFIG_RUST_IPV6_TRANSPORT_STATE
	KUNIT_CASE(ipv6_transport_test_failure_recovery),
#endif
	KUNIT_CASE(ipv6_transport_test_concurrent_protocol),
	KUNIT_CASE(ipv6_transport_test_concurrent_offload),
	{}
};

static struct kunit_suite ipv6_transport_state_test_suite = {
	.name = "ipv6_transport_state",
	.test_cases = ipv6_transport_state_test_cases,
};

kunit_test_suite(ipv6_transport_state_test_suite);
