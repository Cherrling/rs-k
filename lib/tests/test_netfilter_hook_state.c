// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/netfilter-hook-state-rust.h>
#include <linux/netfilter.h>
#include <linux/slab.h>
#include <linux/workqueue.h>
#include <net/net_namespace.h>

#define NETFILTER_HOOK_TEST_WORKERS 4
#define NETFILTER_HOOK_TEST_TIMEOUT_MS 30000

struct netfilter_hook_worker {
	struct work_struct work;
	struct completion start;
	struct completion registered;
	struct completion release;
	struct completion cleaned;
	struct net *net;
	struct nf_hook_ops ops;
	int error;
};

static unsigned int test_hook(void *priv, struct sk_buff *skb,
			      const struct nf_hook_state *state)
{
	return NF_ACCEPT;
}

static void test_init_ops(struct nf_hook_ops *ops, u8 pf, unsigned int hooknum,
			  int priority)
{
	memset(ops, 0, sizeof(*ops));
	ops->hook = test_hook;
	ops->pf = pf;
	ops->hooknum = hooknum;
	ops->priority = priority;
}

static struct net *test_alloc_net(struct kunit *test)
{
	return kunit_kzalloc(test, sizeof(struct net), GFP_KERNEL);
}

static unsigned int test_match_count(struct net *net, u8 pf,
				     unsigned int hooknum,
				     const struct nf_hook_ops *expected)
{
	struct nf_hook_entries __rcu **head;
	struct nf_hook_entries *entries;
	struct nf_hook_ops **ops;
	unsigned int index;
	unsigned int count = 0;

	if (pf == NFPROTO_IPV4)
		head = &net->nf.hooks_ipv4[hooknum];
	else if (pf == NFPROTO_IPV6)
		head = &net->nf.hooks_ipv6[hooknum];
	else
		return 0;

	entries = rcu_dereference_raw(*head);
	if (!entries)
		return 0;

	ops = nf_hook_entries_get_hook_ops(entries);
	for (index = 0; index < entries->num_hook_entries; index++)
		if (ops[index] == expected)
			count++;

	return count;
}

static void netfilter_hook_test_pf_lifecycle(struct kunit *test)
{
	struct nf_hook_ops ops;
	struct net *net;

	net = test_alloc_net(test);
	KUNIT_ASSERT_NOT_NULL(test, net);
	test_init_ops(&ops, NFPROTO_IPV4, NF_INET_LOCAL_IN, 0);

	KUNIT_EXPECT_EQ(test, 0, nf_register_net_hook(net, &ops));
	KUNIT_EXPECT_EQ(test, 1,
			test_match_count(net, NFPROTO_IPV4, NF_INET_LOCAL_IN,
					 &ops));
	KUNIT_EXPECT_EQ(test, 0,
			test_match_count(net, NFPROTO_IPV6, NF_INET_LOCAL_IN,
					 &ops));

	nf_unregister_net_hook(net, &ops);
	KUNIT_EXPECT_EQ(test, 0,
			test_match_count(net, NFPROTO_IPV4, NF_INET_LOCAL_IN,
					 &ops));
}

static void netfilter_hook_test_inet_fanout(struct kunit *test)
{
	struct nf_hook_ops ops;
	struct net *net;

	net = test_alloc_net(test);
	KUNIT_ASSERT_NOT_NULL(test, net);
	test_init_ops(&ops, NFPROTO_INET, NF_INET_LOCAL_OUT, 0);

	KUNIT_EXPECT_EQ(test, 0, nf_register_net_hook(net, &ops));
	KUNIT_EXPECT_EQ(test, 1,
			test_match_count(net, NFPROTO_IPV4, NF_INET_LOCAL_OUT,
					 &ops));
	KUNIT_EXPECT_EQ(test, 1,
			test_match_count(net, NFPROTO_IPV6, NF_INET_LOCAL_OUT,
					 &ops));

	nf_unregister_net_hook(net, &ops);
	KUNIT_EXPECT_EQ(test, 0,
			test_match_count(net, NFPROTO_IPV4, NF_INET_LOCAL_OUT,
					 &ops));
	KUNIT_EXPECT_EQ(test, 0,
			test_match_count(net, NFPROTO_IPV6, NF_INET_LOCAL_OUT,
					 &ops));
}

static void netfilter_hook_test_ingress_rejection(struct kunit *test)
{
	struct nf_hook_ops ops;
	struct net *net;
	int result;

	net = test_alloc_net(test);
	KUNIT_ASSERT_NOT_NULL(test, net);
	test_init_ops(&ops, NFPROTO_INET, NF_INET_INGRESS, 0);

	result = nf_register_net_hook(net, &ops);
	KUNIT_EXPECT_TRUE(test, result < 0);
	KUNIT_EXPECT_EQ(test, 0,
			test_match_count(net, NFPROTO_IPV4, NF_INET_LOCAL_IN,
					 &ops));
	KUNIT_EXPECT_EQ(test, 0,
			test_match_count(net, NFPROTO_IPV6, NF_INET_LOCAL_IN,
					 &ops));
}

static void netfilter_hook_test_batch_lifecycle(struct kunit *test)
{
	struct nf_hook_ops ops[2];
	struct net *net;

	net = test_alloc_net(test);
	KUNIT_ASSERT_NOT_NULL(test, net);
	test_init_ops(&ops[0], NFPROTO_INET, NF_INET_LOCAL_IN, 0);
	test_init_ops(&ops[1], NFPROTO_INET, NF_INET_LOCAL_OUT, 0);

	KUNIT_EXPECT_EQ(test, 0,
			nf_register_net_hooks(net, ops, ARRAY_SIZE(ops)));
	KUNIT_EXPECT_EQ(test, 1,
			test_match_count(net, NFPROTO_IPV4, NF_INET_LOCAL_IN,
					 &ops[0]));
	KUNIT_EXPECT_EQ(test, 1,
			test_match_count(net, NFPROTO_IPV6, NF_INET_LOCAL_IN,
					 &ops[0]));
	KUNIT_EXPECT_EQ(test, 1,
			test_match_count(net, NFPROTO_IPV4, NF_INET_LOCAL_OUT,
					 &ops[1]));
	KUNIT_EXPECT_EQ(test, 1,
			test_match_count(net, NFPROTO_IPV6, NF_INET_LOCAL_OUT,
					 &ops[1]));

	nf_unregister_net_hooks(net, ops, ARRAY_SIZE(ops));
	KUNIT_EXPECT_EQ(test, 0,
			test_match_count(net, NFPROTO_IPV4, NF_INET_LOCAL_IN,
					 &ops[0]));
	KUNIT_EXPECT_EQ(test, 0,
			test_match_count(net, NFPROTO_IPV6, NF_INET_LOCAL_OUT,
					 &ops[1]));
}

static void netfilter_hook_test_batch_rollback(struct kunit *test)
{
	struct nf_hook_ops ops[2];
	struct net *net;
	int result;

	net = test_alloc_net(test);
	KUNIT_ASSERT_NOT_NULL(test, net);
	test_init_ops(&ops[0], NFPROTO_INET, NF_INET_LOCAL_IN, 0);
	test_init_ops(&ops[1], NFPROTO_NETDEV, NF_NETDEV_INGRESS, 0);

	result = nf_register_net_hooks(net, ops, ARRAY_SIZE(ops));
	KUNIT_EXPECT_TRUE(test, result < 0);
	KUNIT_EXPECT_EQ(test, 0,
			test_match_count(net, NFPROTO_IPV4, NF_INET_LOCAL_IN,
					 &ops[0]));
	KUNIT_EXPECT_EQ(test, 0,
			test_match_count(net, NFPROTO_IPV6, NF_INET_LOCAL_IN,
					 &ops[0]));
}

#ifdef CONFIG_RUST_NETFILTER_HOOK_STATE
static void netfilter_hook_test_failure_recovery(struct kunit *test)
{
	struct nf_hook_ops ops[2];
	struct net *net;
	unsigned int stage;

	net = test_alloc_net(test);
	KUNIT_ASSERT_NOT_NULL(test, net);
	rust_netfilter_hook_state_test_reset();

	test_init_ops(&ops[0], NFPROTO_INET, NF_INET_LOCAL_IN, 0);
	stage = RUST_NETFILTER_HOOK_STATE_TEST_FAIL_INET_V6;
	rust_netfilter_hook_state_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -EIO, nf_register_net_hook(net, &ops[0]));
	KUNIT_EXPECT_EQ(test, 0,
			test_match_count(net, NFPROTO_IPV4, NF_INET_LOCAL_IN,
					 &ops[0]));
	KUNIT_EXPECT_EQ(test, 1,
			rust_netfilter_hook_state_test_failure_count());

	rust_netfilter_hook_state_test_reset();
	test_init_ops(&ops[0], NFPROTO_INET, NF_INET_LOCAL_IN, 0);
	test_init_ops(&ops[1], NFPROTO_INET, NF_INET_LOCAL_OUT, 0);
	stage = RUST_NETFILTER_HOOK_STATE_TEST_FAIL_BATCH;
	rust_netfilter_hook_state_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -EIO,
			nf_register_net_hooks(net, ops, ARRAY_SIZE(ops)));
	KUNIT_EXPECT_EQ(test, 0,
			test_match_count(net, NFPROTO_IPV4, NF_INET_LOCAL_IN,
					 &ops[0]));
	KUNIT_EXPECT_EQ(test, 0,
			test_match_count(net, NFPROTO_IPV6, NF_INET_LOCAL_IN,
					 &ops[0]));
	KUNIT_EXPECT_EQ(test, 1,
			rust_netfilter_hook_state_test_failure_count());
	rust_netfilter_hook_state_test_reset();
}
#endif

static void netfilter_hook_worker(struct work_struct *work)
{
	struct netfilter_hook_worker *worker =
		container_of(work, struct netfilter_hook_worker, work);

	wait_for_completion(&worker->start);
	worker->error = nf_register_net_hook(worker->net, &worker->ops);
	complete(&worker->registered);
	wait_for_completion(&worker->release);
	if (!worker->error)
		nf_unregister_net_hook(worker->net, &worker->ops);
	complete(&worker->cleaned);
}

static void netfilter_hook_test_concurrent(struct kunit *test)
{
	struct netfilter_hook_worker *workers;
	struct net *net;
	unsigned int index;

	net = test_alloc_net(test);
	KUNIT_ASSERT_NOT_NULL(test, net);
	workers = kunit_kcalloc(test, NETFILTER_HOOK_TEST_WORKERS,
				sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	if (!IS_ENABLED(CONFIG_SMP)) {
		kunit_skip(test, "requires SMP worker concurrency");
		return;
	}

	for (index = 0; index < NETFILTER_HOOK_TEST_WORKERS; index++) {
		workers[index].net = net;
		test_init_ops(&workers[index].ops, NFPROTO_INET,
			      NF_INET_LOCAL_IN, index);
		init_completion(&workers[index].start);
		init_completion(&workers[index].registered);
		init_completion(&workers[index].release);
		init_completion(&workers[index].cleaned);
		INIT_WORK(&workers[index].work, netfilter_hook_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}

	for (index = 0; index < NETFILTER_HOOK_TEST_WORKERS; index++)
		complete(&workers[index].start);
	for (index = 0; index < NETFILTER_HOOK_TEST_WORKERS; index++) {
		struct completion *completion = &workers[index].registered;
		unsigned long timeout =
			msecs_to_jiffies(NETFILTER_HOOK_TEST_TIMEOUT_MS);
		unsigned long completed;

		completed = wait_for_completion_timeout(completion, timeout);
		KUNIT_EXPECT_TRUE(test, completed);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
		KUNIT_EXPECT_EQ(test, 1,
				test_match_count(net, NFPROTO_IPV4,
						 NF_INET_LOCAL_IN,
						 &workers[index].ops));
		KUNIT_EXPECT_EQ(test, 1,
				test_match_count(net, NFPROTO_IPV6,
						 NF_INET_LOCAL_IN,
						 &workers[index].ops));
	}

	for (index = 0; index < NETFILTER_HOOK_TEST_WORKERS; index++)
		complete(&workers[index].release);
	for (index = 0; index < NETFILTER_HOOK_TEST_WORKERS; index++) {
		struct completion *completion = &workers[index].cleaned;
		unsigned long timeout =
			msecs_to_jiffies(NETFILTER_HOOK_TEST_TIMEOUT_MS);
		unsigned long completed;

		completed = wait_for_completion_timeout(completion, timeout);
		KUNIT_EXPECT_TRUE(test, completed);
		KUNIT_EXPECT_EQ(test, 0,
				test_match_count(net, NFPROTO_IPV4,
						 NF_INET_LOCAL_IN,
						 &workers[index].ops));
		KUNIT_EXPECT_EQ(test, 0,
				test_match_count(net, NFPROTO_IPV6,
						 NF_INET_LOCAL_IN,
						 &workers[index].ops));
	}
}

static struct kunit_case netfilter_hook_state_test_cases[] = {
	KUNIT_CASE(netfilter_hook_test_pf_lifecycle),
	KUNIT_CASE(netfilter_hook_test_inet_fanout),
	KUNIT_CASE(netfilter_hook_test_ingress_rejection),
	KUNIT_CASE(netfilter_hook_test_batch_lifecycle),
	KUNIT_CASE(netfilter_hook_test_batch_rollback),
#ifdef CONFIG_RUST_NETFILTER_HOOK_STATE
	KUNIT_CASE(netfilter_hook_test_failure_recovery),
#endif
	KUNIT_CASE(netfilter_hook_test_concurrent),
	{}
};

static struct kunit_suite netfilter_hook_state_test_suite = {
	.name = "netfilter_hook_state",
	.test_cases = netfilter_hook_state_test_cases,
};

kunit_test_suite(netfilter_hook_state_test_suite);
