// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/device.h>
#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/device.h>
#include <linux/err.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/phy/phy.h>
#include <linux/phy-provider-registry-state-rust.h>
#include <linux/sched.h>

#define PHY_PROVIDER_TEST_WORKERS 4
#define PHY_PROVIDER_TEST_ROUNDS 64
#define PHY_PROVIDER_TEST_TIMEOUT (30 * HZ)

struct phy_provider_test_nodes {
	struct device_node root;
	struct device_node child;
	struct device_node sibling;
	struct device_node unrelated;
};

struct phy_provider_test_slot {
	struct phy_provider *provider;
};

static struct phy *phy_provider_test_xlate(struct device *dev,
					   const struct of_phandle_args *args)
{
	return ERR_PTR(-ENODEV);
}

static void phy_provider_test_release_slot(void *data)
{
	struct phy_provider_test_slot *slot = data;

	if (slot->provider)
		of_phy_provider_unregister(slot->provider);
}

static void phy_provider_test_clear_device_node(void *data)
{
	struct device *dev = data;

	dev->of_node = NULL;
}

static int phy_provider_test_attach_node(struct kunit *test, struct device *dev,
					 struct device_node *node)
{
	dev->of_node = node;

	return kunit_add_action_or_reset(
		test, phy_provider_test_clear_device_node, dev);
}

static struct phy_provider_test_slot *
phy_provider_test_track(struct kunit *test, struct phy_provider *provider)
{
	struct phy_provider_test_slot *slot;
	int ret;

	slot = kunit_kzalloc(test, sizeof(*slot), GFP_KERNEL);
	if (!slot) {
		of_phy_provider_unregister(provider);
		return ERR_PTR(-ENOMEM);
	}
	slot->provider = provider;
	ret = kunit_add_action_or_reset(test, phy_provider_test_release_slot,
					slot);
	if (ret)
		return ERR_PTR(ret);

	return slot;
}

static void phy_provider_test_init_nodes(struct phy_provider_test_nodes *nodes)
{
	memset(nodes, 0, sizeof(*nodes));
	nodes->root.name = "root";
	nodes->root.full_name = "/root";
	nodes->child.name = "child";
	nodes->child.full_name = "/root/child";
	nodes->sibling.name = "sibling";
	nodes->sibling.full_name = "/root/sibling";
	nodes->unrelated.name = "unrelated";
	nodes->unrelated.full_name = "/root/unrelated";
	nodes->root.child = &nodes->child;
	nodes->child.parent = &nodes->root;
	nodes->child.sibling = &nodes->sibling;
	nodes->sibling.parent = &nodes->root;
}

static struct phy_provider_test_nodes *
phy_provider_test_add_nodes(struct kunit *test)
{
	struct phy_provider_test_nodes *nodes;

	nodes = kunit_kzalloc(test, sizeof(*nodes), GFP_KERNEL);
	if (!nodes)
		return NULL;
	phy_provider_test_init_nodes(nodes);

	return nodes;
}

static void phy_provider_test_case_registry_lifecycle(struct kunit *test)
{
	struct phy_provider_test_nodes *nodes;
	struct phy_provider_test_slot *first_slot, *second_slot;
	struct phy_provider *first, *second, *found;
	struct device *dev;

	if (IS_ENABLED(CONFIG_OF_DYNAMIC)) {
		kunit_skip(test, "synthetic OF nodes require static OF nodes");
		return;
	}

	dev = kunit_device_register(test, "phy-provider-registry");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	nodes = phy_provider_test_add_nodes(test);
	KUNIT_ASSERT_NOT_NULL(test, nodes);
	KUNIT_ASSERT_EQ(test, 0,
			phy_provider_test_attach_node(test, dev, &nodes->root));

	first = __of_phy_provider_register(dev, NULL, NULL,
					   phy_provider_test_xlate);
	KUNIT_ASSERT_FALSE(test, IS_ERR(first));
	KUNIT_EXPECT_PTR_EQ(test, first->dev, dev);
	KUNIT_EXPECT_PTR_EQ(test, first->children, &nodes->root);
	KUNIT_EXPECT_TRUE(test, first->of_xlate == phy_provider_test_xlate);
	first_slot = phy_provider_test_track(test, first);
	KUNIT_ASSERT_FALSE(test, IS_ERR(first_slot));

	second = __of_phy_provider_register(dev, NULL, NULL,
					    phy_provider_test_xlate);
	KUNIT_ASSERT_FALSE(test, IS_ERR(second));
	second_slot = phy_provider_test_track(test, second);
	KUNIT_ASSERT_FALSE(test, IS_ERR(second_slot));

	found = phy_provider_registry_test_lookup(&nodes->root);
	KUNIT_EXPECT_PTR_EQ(test, found, first);

	of_phy_provider_unregister(first);
	first_slot->provider = NULL;
	found = phy_provider_registry_test_lookup(&nodes->root);
	KUNIT_EXPECT_PTR_EQ(test, found, second);

	of_phy_provider_unregister(second);
	second_slot->provider = NULL;
	found = phy_provider_registry_test_lookup(&nodes->root);
	KUNIT_EXPECT_TRUE(test, IS_ERR(found));
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER, PTR_ERR(found));
}

static void phy_provider_test_case_ancestry_and_lookup(struct kunit *test)
{
	struct phy_provider_test_nodes *nodes;
	struct phy_provider_test_slot *slot;
	struct phy_provider *provider, *found;
	struct device *dev;

	if (!IS_ENABLED(CONFIG_OF) || IS_ENABLED(CONFIG_OF_DYNAMIC)) {
		kunit_skip(test, "requires static OF node traversal");
		return;
	}

	dev = kunit_device_register(test, "phy-provider-ancestry");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	nodes = phy_provider_test_add_nodes(test);
	KUNIT_ASSERT_NOT_NULL(test, nodes);
	KUNIT_ASSERT_EQ(test, 0,
			phy_provider_test_attach_node(test, dev, &nodes->root));

	provider = __of_phy_provider_register(dev, &nodes->unrelated, NULL,
					      phy_provider_test_xlate);
	KUNIT_ASSERT_TRUE(test, IS_ERR(provider));
	KUNIT_EXPECT_EQ(test, -EINVAL, PTR_ERR(provider));

	provider = __of_phy_provider_register(dev, &nodes->root, NULL,
					      phy_provider_test_xlate);
	KUNIT_ASSERT_FALSE(test, IS_ERR(provider));
	slot = phy_provider_test_track(test, provider);
	KUNIT_ASSERT_FALSE(test, IS_ERR(slot));

	found = phy_provider_registry_test_lookup(&nodes->root);
	KUNIT_EXPECT_PTR_EQ(test, found, provider);
	found = phy_provider_registry_test_lookup(&nodes->child);
	KUNIT_EXPECT_PTR_EQ(test, found, provider);
	found = phy_provider_registry_test_lookup(&nodes->sibling);
	KUNIT_EXPECT_PTR_EQ(test, found, provider);
	found = phy_provider_registry_test_lookup(&nodes->unrelated);
	KUNIT_EXPECT_TRUE(test, IS_ERR(found));
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER, PTR_ERR(found));

	of_phy_provider_unregister(ERR_PTR(-EINVAL));

	of_phy_provider_unregister(provider);
	slot->provider = NULL;
}

static void phy_provider_test_case_managed_lifecycle(struct kunit *test)
{
	struct phy_provider *provider;
	struct device *dev;

	dev = kunit_device_register(test, "phy-provider-managed");
	KUNIT_ASSERT_NOT_NULL(test, dev);

	provider = __devm_of_phy_provider_register(dev, NULL, NULL,
						   phy_provider_test_xlate);
	KUNIT_ASSERT_FALSE(test, IS_ERR(provider));
	devm_of_phy_provider_unregister(dev, provider);

	provider = __devm_of_phy_provider_register(dev, NULL, NULL,
						   phy_provider_test_xlate);
	KUNIT_ASSERT_FALSE(test, IS_ERR(provider));
	kunit_device_unregister(test, dev);
}

static void phy_provider_test_case_error_paths(struct kunit *test)
{
	struct phy_provider *ret;
	struct device *dev;

	kunit_warning_suppress(test)
	{
		ret = __of_phy_provider_register(NULL, NULL, NULL,
						 phy_provider_test_xlate);
		KUNIT_EXPECT_EQ(test, -EINVAL, PTR_ERR(ret));
		KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 1);
	}

	dev = kunit_device_register(test, "phy-provider-error");
	KUNIT_ASSERT_NOT_NULL(test, dev);

	kunit_warning_suppress(test)
	{
		devm_of_phy_provider_unregister(dev, ERR_PTR(-ENOENT));
		KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 1);
	}

	of_phy_provider_unregister(ERR_PTR(-EINVAL));
}

static void phy_provider_test_case_final_cleanup(struct kunit *test)
{
	struct phy_provider_test_nodes *nodes;
	struct phy_provider *providers[8];
	struct phy_provider_test_slot *slots[8];
	struct device *dev;
	unsigned int index;

	if (IS_ENABLED(CONFIG_OF_DYNAMIC)) {
		kunit_skip(test, "synthetic OF nodes require static OF nodes");
		return;
	}

	dev = kunit_device_register(test, "phy-provider-final");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	nodes = phy_provider_test_add_nodes(test);
	KUNIT_ASSERT_NOT_NULL(test, nodes);
	KUNIT_ASSERT_EQ(test, 0,
			phy_provider_test_attach_node(test, dev, &nodes->root));

	for (index = 0; index < ARRAY_SIZE(providers); index++) {
		providers[index] = __of_phy_provider_register(
			dev, NULL, NULL, phy_provider_test_xlate);
		KUNIT_ASSERT_FALSE(test, IS_ERR(providers[index]));
		slots[index] = phy_provider_test_track(test, providers[index]);
		KUNIT_ASSERT_FALSE(test, IS_ERR(slots[index]));
	}

	for (index = 0; index < ARRAY_SIZE(providers); index++) {
		of_phy_provider_unregister(providers[index]);
		slots[index]->provider = NULL;
	}

	KUNIT_EXPECT_TRUE(
		test, IS_ERR(phy_provider_registry_test_lookup(&nodes->root)));
}

struct phy_provider_test_worker {
	struct completion complete;
	struct phy_provider_test_worker_set *set;
	struct device dev;
	struct device_node node;
	unsigned int index;
	struct task_struct *task;
};

struct phy_provider_test_worker_set {
	atomic_t done;
	atomic_t errors;
	struct phy_provider_test_worker workers[PHY_PROVIDER_TEST_WORKERS];
};

static int phy_provider_test_worker(void *data)
{
	struct phy_provider_test_worker *worker = data;
	struct phy_provider_test_worker_set *set = worker->set;
	unsigned int round;

	for (round = 0; round < PHY_PROVIDER_TEST_ROUNDS; round++) {
		struct phy_provider *provider, *found;

		provider = __of_phy_provider_register(&worker->dev, NULL, NULL,
						      phy_provider_test_xlate);
		if (IS_ERR(provider)) {
			atomic_inc(&set->errors);
			continue;
		}

		found = phy_provider_registry_test_lookup(&worker->node);
		if (found != provider)
			atomic_inc(&set->errors);

		of_phy_provider_unregister(provider);
		found = phy_provider_registry_test_lookup(&worker->node);
		if (!IS_ERR(found) || PTR_ERR(found) != -EPROBE_DEFER)
			atomic_inc(&set->errors);
	}

	atomic_inc(&set->done);
	complete(&worker->complete);
	while (!kthread_should_stop())
		schedule();

	return 0;
}

static void phy_provider_test_stop_workers(void *data)
{
	struct phy_provider_test_worker_set *set = data;
	unsigned int index;

	for (index = 0; index < PHY_PROVIDER_TEST_WORKERS; index++)
		if (set->workers[index].task &&
		    !IS_ERR(set->workers[index].task))
			kthread_stop(set->workers[index].task);
}

static void phy_provider_test_case_concurrent(struct kunit *test)
{
	struct phy_provider_test_worker_set *set;
	unsigned long timeout;
	unsigned int index;
	int ret;

	if (num_online_cpus() < PHY_PROVIDER_TEST_WORKERS) {
		kunit_skip(test, "requires four online CPUs");
		return;
	}
	if (IS_ENABLED(CONFIG_OF_DYNAMIC)) {
		kunit_skip(test, "synthetic OF nodes require static OF nodes");
		return;
	}

	set = kunit_kzalloc(test, sizeof(*set), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, set);
	for (index = 0; index < PHY_PROVIDER_TEST_WORKERS; index++) {
		struct phy_provider_test_worker *worker = &set->workers[index];

		init_completion(&worker->complete);
		worker->set = set;
		worker->index = index;
		memset(&worker->dev, 0, sizeof(worker->dev));
		memset(&worker->node, 0, sizeof(worker->node));
		worker->dev.of_node = &worker->node;
	}
	atomic_set(&set->done, 0);
	atomic_set(&set->errors, 0);

	ret = kunit_add_action_or_reset(test, phy_provider_test_stop_workers,
					set);
	KUNIT_ASSERT_EQ(test, 0, ret);
	for (index = 0; index < PHY_PROVIDER_TEST_WORKERS; index++) {
		set->workers[index].task = kthread_run(phy_provider_test_worker,
						       &set->workers[index],
						       "phy-provider-%u",
						       index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(set->workers[index].task));
	}

	for (index = 0; index < PHY_PROVIDER_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(
			&set->workers[index].complete,
			PHY_PROVIDER_TEST_TIMEOUT);
		KUNIT_ASSERT_GT(test, timeout, 0);
	}

	KUNIT_EXPECT_EQ(test, PHY_PROVIDER_TEST_WORKERS,
			atomic_read(&set->done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&set->errors));
	kunit_remove_action(test, phy_provider_test_stop_workers, set);
	phy_provider_test_stop_workers(set);
}

#ifdef CONFIG_RUST_PHY_PROVIDER_REGISTRY_STATE

static void phy_provider_test_case_direct_entries(struct kunit *test)
{
	static const struct {
		u32 stage;
		u32 minimum;
	} expected_stages[] = {
		{ RUST_PHY_PROVIDER_STAGE_LOOKUP_ENTRY, 4U },
		{ RUST_PHY_PROVIDER_STAGE_LOOKUP_LIST_MATCH, 2U },
		{ RUST_PHY_PROVIDER_STAGE_LOOKUP_MISS, 2U },
		{ RUST_PHY_PROVIDER_STAGE_REGISTER_ENTRY, 2U },
		{ RUST_PHY_PROVIDER_STAGE_REGISTER_ANCESTRY, 2U },
		{ RUST_PHY_PROVIDER_STAGE_REGISTER_ALLOC, 2U },
		{ RUST_PHY_PROVIDER_STAGE_REGISTER_LINK, 2U },
		{ RUST_PHY_PROVIDER_STAGE_REGISTER_PUBLISHED, 2U },
		{ RUST_PHY_PROVIDER_STAGE_DEVM_ENTRY, 1U },
		{ RUST_PHY_PROVIDER_STAGE_DEVM_ALLOC, 1U },
		{ RUST_PHY_PROVIDER_STAGE_DEVM_BUILT, 1U },
		{ RUST_PHY_PROVIDER_STAGE_DEVM_PUBLISHED, 1U },
		{ RUST_PHY_PROVIDER_STAGE_UNREGISTER_ENTRY, 2U },
		{ RUST_PHY_PROVIDER_STAGE_UNREGISTER_LINK, 2U },
		{ RUST_PHY_PROVIDER_STAGE_UNREGISTER_FINAL, 2U },
		{ RUST_PHY_PROVIDER_STAGE_DEVM_UNREGISTER_ENTRY, 1U },
		{ RUST_PHY_PROVIDER_STAGE_DEVM_RELEASE, 1U },
		{ RUST_PHY_PROVIDER_STAGE_DEVM_RESULT, 1U },
	};
	struct phy_provider_test_nodes *nodes;
	struct phy_provider_test_slot *slot;
	struct phy_provider *provider, *found;
	struct device *dev;
	unsigned int index;

	if (IS_ENABLED(CONFIG_OF_DYNAMIC)) {
		kunit_skip(test, "synthetic OF nodes require static OF nodes");
		return;
	}

	rust_phy_provider_registry_test_reset();
	dev = kunit_device_register(test, "phy-provider-direct");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	nodes = phy_provider_test_add_nodes(test);
	KUNIT_ASSERT_NOT_NULL(test, nodes);
	KUNIT_ASSERT_EQ(test, 0,
			phy_provider_test_attach_node(test, dev, &nodes->root));

	provider = __of_phy_provider_register(dev, &nodes->root, NULL,
					      phy_provider_test_xlate);
	KUNIT_ASSERT_FALSE(test, IS_ERR(provider));
	slot = phy_provider_test_track(test, provider);
	KUNIT_ASSERT_FALSE(test, IS_ERR(slot));
	found = phy_provider_registry_test_lookup(&nodes->root);
	KUNIT_EXPECT_PTR_EQ(test, found, provider);
	of_phy_provider_unregister(provider);
	slot->provider = NULL;
	found = phy_provider_registry_test_lookup(&nodes->root);
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER, PTR_ERR(found));

	provider = __devm_of_phy_provider_register(dev, NULL, NULL,
						   phy_provider_test_xlate);
	KUNIT_ASSERT_FALSE(test, IS_ERR(provider));
	found = phy_provider_registry_test_lookup(&nodes->root);
	KUNIT_EXPECT_PTR_EQ(test, found, provider);
	devm_of_phy_provider_unregister(dev, provider);
	found = phy_provider_registry_test_lookup(&nodes->root);
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER, PTR_ERR(found));

	for (index = 0; index < ARRAY_SIZE(expected_stages); index++) {
		KUNIT_EXPECT_GE(test,
				rust_phy_provider_registry_test_count(
					expected_stages[index].stage),
				expected_stages[index].minimum);
	}
}

static void phy_provider_test_case_failure_rollback(struct kunit *test)
{
	struct phy_provider_test_nodes *nodes;
	struct phy_provider_test_slot *slot;
	struct phy_provider *provider, *found;
	struct device *dev;

	if (IS_ENABLED(CONFIG_OF_DYNAMIC)) {
		kunit_skip(test, "synthetic OF nodes require static OF nodes");
		return;
	}

	dev = kunit_device_register(test, "phy-provider-failure");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	nodes = phy_provider_test_add_nodes(test);
	KUNIT_ASSERT_NOT_NULL(test, nodes);
	KUNIT_ASSERT_EQ(test, 0,
			phy_provider_test_attach_node(test, dev, &nodes->root));
	rust_phy_provider_registry_test_reset();

	rust_phy_provider_registry_test_fail_next(
		RUST_PHY_PROVIDER_FAIL_REGISTER_ALLOC);
	provider = __of_phy_provider_register(dev, NULL, NULL,
					      phy_provider_test_xlate);
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(provider));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_phy_provider_registry_test_failure_count());
	found = phy_provider_registry_test_lookup(&nodes->root);
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER, PTR_ERR(found));

	slot = NULL;
	provider = __of_phy_provider_register(dev, NULL, NULL,
					      phy_provider_test_xlate);
	KUNIT_ASSERT_FALSE(test, IS_ERR(provider));
	slot = phy_provider_test_track(test, provider);
	KUNIT_ASSERT_FALSE(test, IS_ERR(slot));
	of_phy_provider_unregister(provider);
	slot->provider = NULL;

	rust_phy_provider_registry_test_fail_next(
		RUST_PHY_PROVIDER_FAIL_DEVM_ALLOC);
	provider = __devm_of_phy_provider_register(dev, NULL, NULL,
						   phy_provider_test_xlate);
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(provider));
	KUNIT_EXPECT_EQ(test, 2U,
			rust_phy_provider_registry_test_failure_count());
	found = phy_provider_registry_test_lookup(&nodes->root);
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER, PTR_ERR(found));

	rust_phy_provider_registry_test_fail_next(
		RUST_PHY_PROVIDER_FAIL_DEVM_PUBLISH);
	provider = __devm_of_phy_provider_register(dev, NULL, NULL,
						   phy_provider_test_xlate);
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(provider));
	KUNIT_EXPECT_EQ(test, 3U,
			rust_phy_provider_registry_test_failure_count());
	found = phy_provider_registry_test_lookup(&nodes->root);
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER, PTR_ERR(found));

	provider = __devm_of_phy_provider_register(dev, NULL, NULL,
						   phy_provider_test_xlate);
	KUNIT_ASSERT_FALSE(test, IS_ERR(provider));
	found = phy_provider_registry_test_lookup(&nodes->root);
	KUNIT_EXPECT_PTR_EQ(test, found, provider);
	devm_of_phy_provider_unregister(dev, provider);
	found = phy_provider_registry_test_lookup(&nodes->root);
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER, PTR_ERR(found));
}

#endif /* CONFIG_RUST_PHY_PROVIDER_REGISTRY_STATE */

static struct kunit_case phy_provider_test_cases[] = {
	KUNIT_CASE(phy_provider_test_case_registry_lifecycle),
	KUNIT_CASE(phy_provider_test_case_ancestry_and_lookup),
	KUNIT_CASE(phy_provider_test_case_managed_lifecycle),
	KUNIT_CASE(phy_provider_test_case_error_paths),
	KUNIT_CASE(phy_provider_test_case_final_cleanup),
	KUNIT_CASE(phy_provider_test_case_concurrent),
#ifdef CONFIG_RUST_PHY_PROVIDER_REGISTRY_STATE
	KUNIT_CASE(phy_provider_test_case_direct_entries),
	KUNIT_CASE(phy_provider_test_case_failure_rollback),
#endif
	{}
};

static struct kunit_suite phy_provider_test_suite = {
	.name = "phy-provider-registry-state",
	.test_cases = phy_provider_test_cases,
};

kunit_test_suite(phy_provider_test_suite);

MODULE_DESCRIPTION("KUnit tests for native generic PHY provider-registry state");
MODULE_LICENSE("GPL");
