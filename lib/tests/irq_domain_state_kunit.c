// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/irq.h>
#include <linux/irqdomain.h>
#include <linux/irq-domain-state-rust.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/numa.h>
#include <linux/sched.h>
#include <linux/sprintf.h>
#include <linux/string.h>

#define W7_IRD_TIMEOUT (5 * HZ)
#define W7_IRD_WORKERS 4
#define W7_IRD_ITERATIONS 4

struct w7_ird_lifecycle_data {
	bool fail_init;
	unsigned int init_calls;
	unsigned int exit_calls;
};

struct w7_ird_select_data {
	struct fwnode_handle *fwnode;
	bool match_any;
	atomic_t select_calls;
	atomic_t match_calls;
};

struct w7_ird_worker {
	struct completion done;
	unsigned int index;
	bool success;
};

static int w7_ird_test_init(struct irq_domain *domain)
{
	struct w7_ird_lifecycle_data *data = domain->host_data;

	data->init_calls++;
	return data->fail_init ? -EIO : 0;
}

static void w7_ird_test_exit(struct irq_domain *domain)
{
	struct w7_ird_lifecycle_data *data = domain->host_data;

	data->exit_calls++;
}

static int w7_ird_test_select(struct irq_domain *domain,
			      struct irq_fwspec *fwspec,
			      enum irq_domain_bus_token bus_token)
{
	struct w7_ird_select_data *data = domain->host_data;

	atomic_inc(&data->select_calls);
	return fwspec->fwnode == data->fwnode && bus_token == DOMAIN_BUS_WIRED;
}

static int w7_ird_test_match(struct irq_domain *domain,
			     struct device_node *node,
			     enum irq_domain_bus_token bus_token)
{
	struct w7_ird_select_data *data = domain->host_data;

	atomic_inc(&data->match_calls);
	return data->match_any && bus_token == DOMAIN_BUS_ANY;
}

static const struct irq_domain_ops w7_ird_select_ops = {
	.select = w7_ird_test_select,
	.match = w7_ird_test_match,
};

static struct fwnode_handle *w7_ird_fwnode(const char *name)
{
	return irq_domain_alloc_named_fwnode(name);
}

#ifdef CONFIG_RUST_IRQ_DOMAIN_STATE
static void w7_ird_test_reset(void)
{
	rust_irq_domain_state_test_reset();
}

static void w7_ird_expect_complete(struct kunit *test, u32 entry)
{
	KUNIT_EXPECT_GT(test,
			rust_irq_domain_state_test_count(
				entry, RUST_IRQ_DOMAIN_STAGE_COMPLETE),
			0);
}
#else
static void w7_ird_test_reset(void)
{
}
#endif

static void w7_ird_test_lifecycle(struct kunit *test)
{
	struct w7_ird_lifecycle_data data = {};
	struct irq_domain_info parent_info = {};
	struct irq_domain_info child_info = {};
	struct fwnode_handle *parent_fwnode;
	struct fwnode_handle *child_fwnode;
	struct irq_domain *parent;
	struct irq_domain *child;

	w7_ird_test_reset();
	parent_fwnode = w7_ird_fwnode("w7-ird-inst-parent");
	KUNIT_ASSERT_NOT_NULL(test, parent_fwnode);
	child_fwnode = w7_ird_fwnode("w7-ird-inst-child");
	if (!child_fwnode) {
		irq_domain_free_fwnode(parent_fwnode);
		KUNIT_FAIL(test, "child fwnode allocation failed");
		return;
	}

	parent_info.fwnode = parent_fwnode;
	parent_info.size = 4;
	parent_info.hwirq_max = 4;
	parent_info.ops = &irq_domain_simple_ops;
	parent = irq_domain_instantiate(&parent_info);
	if (IS_ERR(parent)) {
		irq_domain_free_fwnode(child_fwnode);
		irq_domain_free_fwnode(parent_fwnode);
		KUNIT_FAIL(test, "parent domain creation failed");
		return;
	}

	child_info.fwnode = child_fwnode;
	child_info.domain_flags = IRQ_DOMAIN_FLAG_NONCORE;
	child_info.size = 4;
	child_info.hwirq_max = 4;
	child_info.ops = &irq_domain_simple_ops;
	child_info.host_data = &data;
	child_info.parent = parent;
	child_info.init = w7_ird_test_init;
	child_info.exit = w7_ird_test_exit;
	data.fail_init = true;
	child = irq_domain_instantiate(&child_info);
	KUNIT_EXPECT_TRUE(test, IS_ERR(child));
	KUNIT_EXPECT_EQ(test, -EIO, PTR_ERR_OR_ZERO(child));
	KUNIT_EXPECT_EQ(test, 1, data.init_calls);
	KUNIT_EXPECT_EQ(test, 0, data.exit_calls);

	data.fail_init = false;
	child = irq_domain_instantiate(&child_info);
	KUNIT_ASSERT_FALSE(test, IS_ERR(child));
	KUNIT_EXPECT_EQ(test, 2, data.init_calls);
	KUNIT_EXPECT_PTR_EQ(test, parent, child->parent);
	KUNIT_EXPECT_PTR_EQ(test, parent->root, child->root);
	KUNIT_EXPECT_PTR_EQ(test, &data, child->host_data);
	KUNIT_EXPECT_TRUE(test, child->flags & IRQ_DOMAIN_FLAG_NONCORE);

	irq_domain_remove(child);
	KUNIT_EXPECT_EQ(test, 1, data.exit_calls);
	irq_domain_remove(parent);
	irq_domain_free_fwnode(child_fwnode);
	irq_domain_free_fwnode(parent_fwnode);

#ifdef CONFIG_RUST_IRQ_DOMAIN_STATE
	w7_ird_expect_complete(test, RUST_IRQ_DOMAIN_ENTRY_INSTANTIATE);
	w7_ird_expect_complete(test, RUST_IRQ_DOMAIN_ENTRY_REMOVE);
#endif
}

static void w7_ird_test_simple_legacy(struct kunit *test)
{
	struct irq_domain *simple;
	struct irq_domain *legacy;
	struct fwnode_handle *simple_fwnode;
	struct fwnode_handle *legacy_fwnode;
	int first_irq;
	unsigned int index;
	int marker;

	w7_ird_test_reset();
	simple_fwnode = w7_ird_fwnode("w7-ird-simple");
	legacy_fwnode = w7_ird_fwnode("w7-ird-legacy");
	if (!simple_fwnode || !legacy_fwnode) {
		irq_domain_free_fwnode(simple_fwnode);
		irq_domain_free_fwnode(legacy_fwnode);
		KUNIT_FAIL(test, "domain fwnode allocation failed");
		return;
	}

	simple = irq_domain_create_simple(simple_fwnode, 4, 0,
					  &irq_domain_simple_ops, &marker);
	if (!simple) {
		irq_domain_free_fwnode(legacy_fwnode);
		irq_domain_free_fwnode(simple_fwnode);
		KUNIT_FAIL(test, "simple domain creation failed");
		return;
	}
	KUNIT_EXPECT_PTR_EQ(test, simple_fwnode, simple->fwnode);
	KUNIT_EXPECT_EQ(test, 4U, simple->revmap_size);
	KUNIT_EXPECT_EQ(test, 4U, simple->hwirq_max);
	KUNIT_EXPECT_PTR_EQ(test, &marker, simple->host_data);
	KUNIT_EXPECT_EQ(test, 0U, simple->mapcount);
	irq_domain_remove(simple);

	first_irq = irq_alloc_descs(-1, 1, 4, NUMA_NO_NODE);
	if (first_irq < 0) {
		irq_domain_free_fwnode(legacy_fwnode);
		KUNIT_FAIL(test, "legacy descriptor allocation failed");
		return;
	}
	legacy = irq_domain_create_legacy(legacy_fwnode, 4, first_irq, 2,
					  &irq_domain_simple_ops, &marker);
	if (!legacy) {
		irq_free_descs(first_irq, 4);
		irq_domain_free_fwnode(legacy_fwnode);
		KUNIT_FAIL(test, "legacy domain creation failed");
		return;
	}
	KUNIT_EXPECT_PTR_EQ(test, legacy_fwnode, legacy->fwnode);
	KUNIT_EXPECT_EQ(test, 6U, legacy->revmap_size);
	KUNIT_EXPECT_EQ(test, 6U, legacy->hwirq_max);
	KUNIT_EXPECT_EQ(test, 4U, legacy->mapcount);
	for (index = 0; index < 4; index++)
		KUNIT_EXPECT_EQ(test, first_irq + index,
				irq_find_mapping(legacy, 2 + index));
	for (index = 0; index < 4; index++)
		irq_dispose_mapping(first_irq + index);
	KUNIT_EXPECT_EQ(test, 0U, legacy->mapcount);
	KUNIT_EXPECT_EQ(test, 0, irq_find_mapping(legacy, 2));
	irq_domain_remove(legacy);
	irq_domain_free_fwnode(legacy_fwnode);

#ifdef CONFIG_RUST_IRQ_DOMAIN_STATE
	w7_ird_expect_complete(test, RUST_IRQ_DOMAIN_ENTRY_CREATE_SIMPLE);
	w7_ird_expect_complete(test, RUST_IRQ_DOMAIN_ENTRY_CREATE_LEGACY);
	w7_ird_expect_complete(test, RUST_IRQ_DOMAIN_ENTRY_REMOVE);
#endif
}

static void w7_ird_test_lookup_default(struct kunit *test)
{
	struct w7_ird_select_data select_data = {};
	struct fwnode_handle *lookup_fwnode;
	struct fwnode_handle *select_fwnode;
	struct irq_domain *lookup;
	struct irq_domain *selected;
	struct irq_fwspec fwspec = {};

	w7_ird_test_reset();
	lookup_fwnode = w7_ird_fwnode("w7-ird-lookup");
	select_fwnode = w7_ird_fwnode("w7-ird-select");
	if (!lookup_fwnode || !select_fwnode) {
		irq_domain_free_fwnode(lookup_fwnode);
		irq_domain_free_fwnode(select_fwnode);
		KUNIT_FAIL(test, "lookup fwnode allocation failed");
		return;
	}

	lookup = irq_domain_create_simple(lookup_fwnode, 4, 0,
					  &irq_domain_simple_ops, NULL);
	if (!lookup) {
		irq_domain_free_fwnode(select_fwnode);
		irq_domain_free_fwnode(lookup_fwnode);
		KUNIT_FAIL(test, "lookup domain creation failed");
		return;
	}
	fwspec.fwnode = lookup_fwnode;
	KUNIT_EXPECT_PTR_EQ(test, lookup,
			    irq_find_matching_fwspec(&fwspec, DOMAIN_BUS_ANY));
	KUNIT_EXPECT_NULL(test,
			  irq_find_matching_fwspec(&fwspec, DOMAIN_BUS_WIRED));

	irq_domain_update_bus_token(lookup, DOMAIN_BUS_WIRED);
	KUNIT_EXPECT_EQ(test, DOMAIN_BUS_WIRED, lookup->bus_token);
	KUNIT_EXPECT_PTR_EQ(test, lookup,
			    irq_find_matching_fwspec(&fwspec,
						     DOMAIN_BUS_WIRED));
	KUNIT_EXPECT_PTR_EQ(test, lookup,
			    irq_find_matching_fwspec(&fwspec, DOMAIN_BUS_ANY));

	irq_set_default_domain(lookup);
	KUNIT_EXPECT_PTR_EQ(test, lookup, irq_get_default_domain());
	irq_domain_remove(lookup);
	KUNIT_EXPECT_NULL(test, irq_get_default_domain());
	irq_domain_free_fwnode(lookup_fwnode);

	select_data.fwnode = select_fwnode;
	selected = irq_domain_create_simple(select_fwnode, 4, 0,
					    &w7_ird_select_ops, &select_data);
	if (!selected) {
		irq_domain_free_fwnode(select_fwnode);
		KUNIT_FAIL(test, "callback domain creation failed");
		return;
	}
	fwspec.fwnode = select_fwnode;
	KUNIT_EXPECT_PTR_EQ(test, selected,
			    irq_find_matching_fwspec(&fwspec,
						     DOMAIN_BUS_WIRED));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&select_data.select_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&select_data.match_calls));

	select_data.match_any = true;
	KUNIT_EXPECT_PTR_EQ(test, selected,
			    irq_find_matching_fwspec(&fwspec, DOMAIN_BUS_ANY));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&select_data.select_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&select_data.match_calls));
	irq_domain_remove(selected);
	irq_domain_free_fwnode(select_fwnode);

#ifdef CONFIG_RUST_IRQ_DOMAIN_STATE
	w7_ird_expect_complete(test, RUST_IRQ_DOMAIN_ENTRY_UPDATE);
	w7_ird_expect_complete(test, RUST_IRQ_DOMAIN_ENTRY_FIND);
	w7_ird_expect_complete(test, RUST_IRQ_DOMAIN_ENTRY_SET_DEFAULT);
	w7_ird_expect_complete(test, RUST_IRQ_DOMAIN_ENTRY_GET_DEFAULT);
	w7_ird_expect_complete(test, RUST_IRQ_DOMAIN_ENTRY_REMOVE);
#endif
}

static bool w7_ird_worker_instantiate(const char *name)
{
	struct fwnode_handle *fwnode;
	struct irq_domain_info info = {};
	struct irq_domain *domain;

	fwnode = w7_ird_fwnode(name);
	if (!fwnode)
		return false;
	info.fwnode = fwnode;
	info.size = 2;
	info.hwirq_max = 2;
	info.ops = &irq_domain_simple_ops;
	domain = irq_domain_instantiate(&info);
	if (IS_ERR(domain)) {
		irq_domain_free_fwnode(fwnode);
		return false;
	}
	irq_domain_remove(domain);
	irq_domain_free_fwnode(fwnode);
	return true;
}

static bool w7_ird_worker_simple_find(const char *name)
{
	struct fwnode_handle *fwnode;
	struct irq_domain *domain;
	struct irq_fwspec fwspec = {};
	bool success = true;

	fwnode = w7_ird_fwnode(name);
	if (!fwnode)
		return false;
	domain = irq_domain_create_simple(fwnode, 2, 0, &irq_domain_simple_ops,
					  NULL);
	if (!domain) {
		irq_domain_free_fwnode(fwnode);
		return false;
	}
	irq_domain_update_bus_token(domain, DOMAIN_BUS_WIRED);
	fwspec.fwnode = fwnode;
	if (irq_find_matching_fwspec(&fwspec, DOMAIN_BUS_WIRED) != domain)
		success = false;
	irq_domain_remove(domain);
	irq_domain_free_fwnode(fwnode);
	return success;
}

static bool w7_ird_worker_legacy(const char *name)
{
	struct fwnode_handle *fwnode;
	struct irq_domain *domain;

	fwnode = w7_ird_fwnode(name);
	if (!fwnode)
		return false;
	domain = irq_domain_create_legacy(fwnode, 0, 0, 0,
					  &irq_domain_simple_ops, NULL);
	if (!domain) {
		irq_domain_free_fwnode(fwnode);
		return false;
	}
	irq_domain_remove(domain);
	irq_domain_free_fwnode(fwnode);
	return true;
}

static int w7_ird_workerfn(void *data)
{
	struct w7_ird_worker *worker = data;
	unsigned int iteration;

	worker->success = true;
	for (iteration = 0; iteration < W7_IRD_ITERATIONS; iteration++) {
		char name[32];

		snprintf(name, sizeof(name), "w7-ird-conc-%u-%u", worker->index,
			 iteration);
		if (!w7_ird_worker_instantiate(name) ||
		    !w7_ird_worker_simple_find(name) ||
		    !w7_ird_worker_legacy(name)) {
			worker->success = false;
			break;
		}
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void w7_ird_test_concurrent(struct kunit *test)
{
	struct w7_ird_worker workers[W7_IRD_WORKERS];
	struct task_struct *tasks[W7_IRD_WORKERS] = {};
	unsigned int index;
	bool created = true;

	w7_ird_test_reset();
	for (index = 0; index < W7_IRD_WORKERS; index++) {
		memset(&workers[index], 0, sizeof(workers[index]));
		workers[index].index = index;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(w7_ird_workerfn, &workers[index],
					   "w7-ird-worker-%u", index);
		if (IS_ERR(tasks[index])) {
			tasks[index] = NULL;
			created = false;
			break;
		}
	}

	for (index = 0; index < W7_IRD_WORKERS; index++) {
		if (!tasks[index])
			continue;
		KUNIT_EXPECT_TRUE(
			test, wait_for_completion_timeout(&workers[index].done,
							  W7_IRD_TIMEOUT));
		KUNIT_EXPECT_TRUE(test, workers[index].success);
	}
	for (index = 0; index < W7_IRD_WORKERS; index++) {
		if (tasks[index])
			kthread_stop(tasks[index]);
	}
	KUNIT_EXPECT_TRUE(test, created);

#ifdef CONFIG_RUST_IRQ_DOMAIN_STATE
	w7_ird_expect_complete(test, RUST_IRQ_DOMAIN_ENTRY_INSTANTIATE);
	w7_ird_expect_complete(test, RUST_IRQ_DOMAIN_ENTRY_CREATE_SIMPLE);
	w7_ird_expect_complete(test, RUST_IRQ_DOMAIN_ENTRY_CREATE_LEGACY);
	w7_ird_expect_complete(test, RUST_IRQ_DOMAIN_ENTRY_UPDATE);
	w7_ird_expect_complete(test, RUST_IRQ_DOMAIN_ENTRY_FIND);
	w7_ird_expect_complete(test, RUST_IRQ_DOMAIN_ENTRY_REMOVE);
#endif
}

#ifdef CONFIG_RUST_IRQ_DOMAIN_STATE

static noinline_for_stack void w7_ird_fail_instantiate(struct kunit *test,
						       u32 stage)
{
	struct fwnode_handle *fwnode = w7_ird_fwnode("w7-ird-fail-inst");
	struct irq_domain_info info = {};
	struct irq_domain *domain;

	KUNIT_ASSERT_NOT_NULL(test, fwnode);
	info.fwnode = fwnode;
	info.size = 4;
	info.hwirq_max = 4;
	info.ops = &irq_domain_simple_ops;
	w7_ird_test_reset();
	rust_irq_domain_state_test_fail_stage(RUST_IRQ_DOMAIN_ENTRY_INSTANTIATE,
					      stage);
	domain = irq_domain_instantiate(&info);
	KUNIT_EXPECT_TRUE(test, IS_ERR(domain));
	KUNIT_EXPECT_EQ(test, 1, rust_irq_domain_state_test_failures());
	KUNIT_EXPECT_TRUE(test, rust_irq_domain_state_test_state_clear());
	KUNIT_EXPECT_EQ(test, 1,
			rust_irq_domain_state_test_count(
				RUST_IRQ_DOMAIN_ENTRY_INSTANTIATE,
				RUST_IRQ_DOMAIN_STAGE_ROLLBACK));

	rust_irq_domain_state_test_reset();
	domain = irq_domain_instantiate(&info);
	KUNIT_ASSERT_FALSE(test, IS_ERR(domain));
	irq_domain_remove(domain);
	irq_domain_free_fwnode(fwnode);
}

static noinline_for_stack void w7_ird_fail_create_simple(struct kunit *test,
							 u32 stage)
{
	struct fwnode_handle *fwnode = w7_ird_fwnode("w7-ird-fail-simple");
	struct irq_domain *domain;

	KUNIT_ASSERT_NOT_NULL(test, fwnode);
	w7_ird_test_reset();
	rust_irq_domain_state_test_fail_stage(
		RUST_IRQ_DOMAIN_ENTRY_CREATE_SIMPLE, stage);
	domain = irq_domain_create_simple(fwnode, 4, 0, &irq_domain_simple_ops,
					  NULL);
	KUNIT_EXPECT_NULL(test, domain);
	KUNIT_EXPECT_EQ(test, 1, rust_irq_domain_state_test_failures());
	KUNIT_EXPECT_TRUE(test, rust_irq_domain_state_test_state_clear());
	KUNIT_EXPECT_EQ(test, 1,
			rust_irq_domain_state_test_count(
				RUST_IRQ_DOMAIN_ENTRY_CREATE_SIMPLE,
				RUST_IRQ_DOMAIN_STAGE_ROLLBACK));

	rust_irq_domain_state_test_reset();
	domain = irq_domain_create_simple(fwnode, 4, 0, &irq_domain_simple_ops,
					  NULL);
	KUNIT_ASSERT_NOT_NULL(test, domain);
	irq_domain_remove(domain);
	irq_domain_free_fwnode(fwnode);
}

static noinline_for_stack void w7_ird_fail_create_legacy(struct kunit *test,
							 u32 stage)
{
	struct fwnode_handle *fwnode = w7_ird_fwnode("w7-ird-fail-legacy");
	struct irq_domain *domain;

	KUNIT_ASSERT_NOT_NULL(test, fwnode);
	w7_ird_test_reset();
	rust_irq_domain_state_test_fail_stage(
		RUST_IRQ_DOMAIN_ENTRY_CREATE_LEGACY, stage);
	domain = irq_domain_create_legacy(fwnode, 0, 0, 0,
					  &irq_domain_simple_ops, NULL);
	KUNIT_EXPECT_NULL(test, domain);
	KUNIT_EXPECT_EQ(test, 1, rust_irq_domain_state_test_failures());
	KUNIT_EXPECT_TRUE(test, rust_irq_domain_state_test_state_clear());
	KUNIT_EXPECT_EQ(test, 1,
			rust_irq_domain_state_test_count(
				RUST_IRQ_DOMAIN_ENTRY_CREATE_LEGACY,
				RUST_IRQ_DOMAIN_STAGE_ROLLBACK));

	rust_irq_domain_state_test_reset();
	domain = irq_domain_create_legacy(fwnode, 0, 0, 0,
					  &irq_domain_simple_ops, NULL);
	KUNIT_ASSERT_NOT_NULL(test, domain);
	irq_domain_remove(domain);
	irq_domain_free_fwnode(fwnode);
}

static noinline_for_stack void w7_ird_fail_remove(struct kunit *test, u32 stage)
{
	struct fwnode_handle *fwnode = w7_ird_fwnode("w7-ird-fail-remove");
	struct irq_domain *domain;

	KUNIT_ASSERT_NOT_NULL(test, fwnode);
	domain = irq_domain_create_simple(fwnode, 4, 0, &irq_domain_simple_ops,
					  NULL);
	KUNIT_ASSERT_NOT_NULL(test, domain);
	w7_ird_test_reset();
	rust_irq_domain_state_test_fail_stage(RUST_IRQ_DOMAIN_ENTRY_REMOVE,
					      stage);
	irq_domain_remove(domain);
	KUNIT_EXPECT_EQ(test, 1, rust_irq_domain_state_test_failures());
	KUNIT_EXPECT_TRUE(test, rust_irq_domain_state_test_state_clear());
	KUNIT_EXPECT_EQ(test, 1,
			rust_irq_domain_state_test_count(
				RUST_IRQ_DOMAIN_ENTRY_REMOVE,
				RUST_IRQ_DOMAIN_STAGE_ROLLBACK));
	KUNIT_EXPECT_NOT_NULL(test, domain->name);

	rust_irq_domain_state_test_reset();
	irq_domain_remove(domain);
	irq_domain_free_fwnode(fwnode);
}

static noinline_for_stack void w7_ird_fail_update(struct kunit *test, u32 stage)
{
	struct fwnode_handle *fwnode = w7_ird_fwnode("w7-ird-fail-update");
	struct irq_domain *domain;

	KUNIT_ASSERT_NOT_NULL(test, fwnode);
	domain = irq_domain_create_simple(fwnode, 4, 0, &irq_domain_simple_ops,
					  NULL);
	KUNIT_ASSERT_NOT_NULL(test, domain);
	w7_ird_test_reset();
	rust_irq_domain_state_test_fail_stage(RUST_IRQ_DOMAIN_ENTRY_UPDATE,
					      stage);
	irq_domain_update_bus_token(domain, DOMAIN_BUS_WIRED);
	KUNIT_EXPECT_EQ(test, 1, rust_irq_domain_state_test_failures());
	KUNIT_EXPECT_TRUE(test, rust_irq_domain_state_test_state_clear());
	KUNIT_EXPECT_EQ(test, 1,
			rust_irq_domain_state_test_count(
				RUST_IRQ_DOMAIN_ENTRY_UPDATE,
				RUST_IRQ_DOMAIN_STAGE_ROLLBACK));
	KUNIT_EXPECT_EQ(test, DOMAIN_BUS_ANY, domain->bus_token);

	rust_irq_domain_state_test_reset();
	irq_domain_update_bus_token(domain, DOMAIN_BUS_WIRED);
	KUNIT_EXPECT_EQ(test, DOMAIN_BUS_WIRED, domain->bus_token);
	irq_domain_remove(domain);
	irq_domain_free_fwnode(fwnode);
}

static noinline_for_stack void w7_ird_fail_find(struct kunit *test, u32 stage)
{
	struct fwnode_handle *fwnode = w7_ird_fwnode("w7-ird-fail-find");
	struct irq_domain *domain;
	struct irq_fwspec fwspec = {};

	KUNIT_ASSERT_NOT_NULL(test, fwnode);
	domain = irq_domain_create_simple(fwnode, 4, 0, &irq_domain_simple_ops,
					  NULL);
	KUNIT_ASSERT_NOT_NULL(test, domain);
	irq_domain_update_bus_token(domain, DOMAIN_BUS_WIRED);
	fwspec.fwnode = fwnode;
	w7_ird_test_reset();
	rust_irq_domain_state_test_fail_stage(RUST_IRQ_DOMAIN_ENTRY_FIND,
					      stage);
	KUNIT_EXPECT_NULL(test,
			  irq_find_matching_fwspec(&fwspec, DOMAIN_BUS_WIRED));
	KUNIT_EXPECT_EQ(test, 1, rust_irq_domain_state_test_failures());
	KUNIT_EXPECT_TRUE(test, rust_irq_domain_state_test_state_clear());
	KUNIT_EXPECT_EQ(test, 1,
			rust_irq_domain_state_test_count(
				RUST_IRQ_DOMAIN_ENTRY_FIND,
				RUST_IRQ_DOMAIN_STAGE_ROLLBACK));

	rust_irq_domain_state_test_reset();
	KUNIT_EXPECT_PTR_EQ(test, domain,
			    irq_find_matching_fwspec(&fwspec,
						     DOMAIN_BUS_WIRED));
	irq_domain_remove(domain);
	irq_domain_free_fwnode(fwnode);
}

static noinline_for_stack void w7_ird_fail_set_default(struct kunit *test,
						       u32 stage)
{
	struct fwnode_handle *fwnode = w7_ird_fwnode("w7-ird-fail-set");
	struct irq_domain *domain;

	KUNIT_ASSERT_NOT_NULL(test, fwnode);
	domain = irq_domain_create_simple(fwnode, 4, 0, &irq_domain_simple_ops,
					  NULL);
	KUNIT_ASSERT_NOT_NULL(test, domain);
	w7_ird_test_reset();
	rust_irq_domain_state_test_fail_stage(RUST_IRQ_DOMAIN_ENTRY_SET_DEFAULT,
					      stage);
	irq_set_default_domain(domain);
	KUNIT_EXPECT_EQ(test, 1, rust_irq_domain_state_test_failures());
	KUNIT_EXPECT_TRUE(test, rust_irq_domain_state_test_state_clear());
	KUNIT_EXPECT_EQ(test, 1,
			rust_irq_domain_state_test_count(
				RUST_IRQ_DOMAIN_ENTRY_SET_DEFAULT,
				RUST_IRQ_DOMAIN_STAGE_ROLLBACK));
	KUNIT_EXPECT_NULL(test, irq_get_default_domain());

	rust_irq_domain_state_test_reset();
	irq_set_default_domain(domain);
	KUNIT_EXPECT_PTR_EQ(test, domain, irq_get_default_domain());
	irq_set_default_domain(NULL);
	irq_domain_remove(domain);
	irq_domain_free_fwnode(fwnode);
}

static noinline_for_stack void w7_ird_fail_get_default(struct kunit *test,
						       u32 stage)
{
	struct fwnode_handle *fwnode = w7_ird_fwnode("w7-ird-fail-get");
	struct irq_domain *domain;

	KUNIT_ASSERT_NOT_NULL(test, fwnode);
	domain = irq_domain_create_simple(fwnode, 4, 0, &irq_domain_simple_ops,
					  NULL);
	KUNIT_ASSERT_NOT_NULL(test, domain);
	irq_set_default_domain(domain);
	w7_ird_test_reset();
	rust_irq_domain_state_test_fail_stage(RUST_IRQ_DOMAIN_ENTRY_GET_DEFAULT,
					      stage);
	KUNIT_EXPECT_NULL(test, irq_get_default_domain());
	KUNIT_EXPECT_EQ(test, 1, rust_irq_domain_state_test_failures());
	KUNIT_EXPECT_TRUE(test, rust_irq_domain_state_test_state_clear());
	KUNIT_EXPECT_EQ(test, 1,
			rust_irq_domain_state_test_count(
				RUST_IRQ_DOMAIN_ENTRY_GET_DEFAULT,
				RUST_IRQ_DOMAIN_STAGE_ROLLBACK));

	rust_irq_domain_state_test_reset();
	KUNIT_EXPECT_PTR_EQ(test, domain, irq_get_default_domain());
	irq_set_default_domain(NULL);
	irq_domain_remove(domain);
	irq_domain_free_fwnode(fwnode);
}

static void w7_ird_test_failure_matrix(struct kunit *test, u32 stage)
{
	w7_ird_fail_instantiate(test, stage);
	w7_ird_fail_create_simple(test, stage);
	w7_ird_fail_create_legacy(test, stage);
	w7_ird_fail_remove(test, stage);
	w7_ird_fail_update(test, stage);
	w7_ird_fail_find(test, stage);
	w7_ird_fail_set_default(test, stage);
	w7_ird_fail_get_default(test, stage);
}

static void w7_ird_test_entry_failures(struct kunit *test)
{
	w7_ird_test_failure_matrix(test, RUST_IRQ_DOMAIN_STAGE_ENTRY);
}

static void w7_ird_test_progress_failures(struct kunit *test)
{
	w7_ird_test_failure_matrix(test, RUST_IRQ_DOMAIN_STAGE_PROGRESS);
}

static void w7_ird_test_observe_all(struct kunit *test)
{
	struct fwnode_handle *fwnode;
	struct irq_domain_info info = {};
	struct irq_domain *domain;
	struct irq_fwspec fwspec = {};

	w7_ird_test_reset();
	fwnode = w7_ird_fwnode("w7-ird-observe");
	KUNIT_ASSERT_NOT_NULL(test, fwnode);

	info.fwnode = fwnode;
	info.size = 2;
	info.hwirq_max = 2;
	info.ops = &irq_domain_simple_ops;
	domain = irq_domain_instantiate(&info);
	KUNIT_ASSERT_FALSE(test, IS_ERR(domain));
	irq_domain_remove(domain);

	domain = irq_domain_create_legacy(fwnode, 0, 0, 0,
					  &irq_domain_simple_ops, NULL);
	KUNIT_ASSERT_NOT_NULL(test, domain);
	irq_domain_remove(domain);

	domain = irq_domain_create_simple(fwnode, 4, 0, &irq_domain_simple_ops,
					  NULL);
	KUNIT_ASSERT_NOT_NULL(test, domain);
	irq_domain_update_bus_token(domain, DOMAIN_BUS_WIRED);
	fwspec.fwnode = fwnode;
	KUNIT_EXPECT_PTR_EQ(test, domain,
			    irq_find_matching_fwspec(&fwspec,
						     DOMAIN_BUS_WIRED));
	irq_set_default_domain(domain);
	KUNIT_EXPECT_PTR_EQ(test, domain, irq_get_default_domain());
	irq_domain_remove(domain);
	KUNIT_EXPECT_NULL(test, irq_get_default_domain());
	irq_domain_free_fwnode(fwnode);

	KUNIT_EXPECT_TRUE(test, rust_irq_domain_state_test_observe_all());
	KUNIT_EXPECT_TRUE(test, rust_irq_domain_state_test_state_clear());
}

#endif /* CONFIG_RUST_IRQ_DOMAIN_STATE */

/* clang-format off */
static struct kunit_case w7_ird_test_cases[] = {
	KUNIT_CASE(w7_ird_test_lifecycle),
	KUNIT_CASE(w7_ird_test_simple_legacy),
	KUNIT_CASE(w7_ird_test_lookup_default),
	KUNIT_CASE(w7_ird_test_concurrent),
#ifdef CONFIG_RUST_IRQ_DOMAIN_STATE
	KUNIT_CASE(w7_ird_test_entry_failures),
	KUNIT_CASE(w7_ird_test_progress_failures),
	KUNIT_CASE(w7_ird_test_observe_all),
#endif
	{}
};

static struct kunit_suite w7_ird_test_suite = {
	.name = "irq-domain-state",
	.test_cases = w7_ird_test_cases,
};

kunit_test_suite(w7_ird_test_suite);
