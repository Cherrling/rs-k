// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/component-framework-state-rust.h>
#include <linux/component.h>
#include <linux/completion.h>
#include <linux/device.h>
#include <linux/slab.h>
#include <linux/string.h>
#include <linux/workqueue.h>

#define COMPONENT_FRAMEWORK_TEST_WORKERS 4
#define COMPONENT_FRAMEWORK_TEST_ITERATIONS 8
#define COMPONENT_FRAMEWORK_TEST_TIMEOUT_MS 30000
#define COMPONENT_FRAMEWORK_TEST_STEPS 16

struct component_framework_test_release {
	atomic_t calls;
};

struct component_framework_test_component {
	struct device dev;
	unsigned int index;
	unsigned int bind_calls;
	unsigned int unbind_calls;
	int bind_result;
	bool bound;
};

struct component_framework_test_master {
	struct device dev;
	unsigned int master_bind_calls;
	unsigned int master_unbind_calls;
	unsigned int bind_order[COMPONENT_FRAMEWORK_TEST_STEPS];
	unsigned int bind_count;
	unsigned int unbind_order[COMPONENT_FRAMEWORK_TEST_STEPS];
	unsigned int unbind_count;
};

struct component_framework_test_context {
	struct component_framework_test_master master;
	struct component_framework_test_component first;
	struct component_framework_test_component second;
	struct component_match *match;
	bool master_initialized;
	bool first_initialized;
	bool second_initialized;
	bool master_added;
	bool first_added;
	bool second_added;
};

struct component_framework_test_worker {
	struct work_struct work;
	unsigned int index;
	struct completion done;
	int error;
};

struct component_framework_test_typed_key {
	struct device *dev;
	int subcomponent;
};

static void component_framework_test_device_release(struct device *dev)
{
}

static int component_framework_test_init_master(
	struct component_framework_test_master *master, const char *name)
{
	int ret;

	memset(master, 0, sizeof(*master));
	master->dev.release = component_framework_test_device_release;
	device_initialize(&master->dev);
	ret = dev_set_name(&master->dev, "%s", name);
	if (ret)
		put_device(&master->dev);
	return ret;
}

static int component_framework_test_init_component(
	struct component_framework_test_component *component, const char *name,
	unsigned int index)
{
	int ret;

	memset(component, 0, sizeof(*component));
	component->index = index;
	component->dev.release = component_framework_test_device_release;
	device_initialize(&component->dev);
	ret = dev_set_name(&component->dev, "%s", name);
	if (ret)
		put_device(&component->dev);
	return ret;
}

static void component_framework_test_put_master(
	struct component_framework_test_context *context)
{
	if (context->master_initialized) {
		put_device(&context->master.dev);
		context->master_initialized = false;
	}
}

static void component_framework_test_put_components(
	struct component_framework_test_context *context)
{
	if (context->second_initialized) {
		put_device(&context->second.dev);
		context->second_initialized = false;
	}
	if (context->first_initialized) {
		put_device(&context->first.dev);
		context->first_initialized = false;
	}
}

static int component_framework_test_bind_common(struct device *component_dev,
						struct device *master_dev,
						void *data, unsigned int label)
{
	struct component_framework_test_component *component = container_of(
		component_dev, struct component_framework_test_component, dev);
	struct component_framework_test_master *master = container_of(
		master_dev, struct component_framework_test_master, dev);

	if (data != master)
		return -EINVAL;
	if (master->bind_count < COMPONENT_FRAMEWORK_TEST_STEPS)
		master->bind_order[master->bind_count] = label;
	master->bind_count++;
	component->bind_calls++;
	if (component->bind_result) {
		component->bound = false;
		return component->bind_result;
	}
	component->bound = true;
	return 0;
}

static int component_framework_test_bind_first(struct device *component_dev,
					       struct device *master_dev,
					       void *data)
{
	struct component_framework_test_component *component = container_of(
		component_dev, struct component_framework_test_component, dev);

	return component_framework_test_bind_common(component_dev, master_dev,
						    data, component->index);
}

static int component_framework_test_bind_typed_one(struct device *component_dev,
						   struct device *master_dev,
						   void *data)
{
	return component_framework_test_bind_common(component_dev, master_dev,
						    data, 10);
}

static int component_framework_test_bind_typed_two(struct device *component_dev,
						   struct device *master_dev,
						   void *data)
{
	return component_framework_test_bind_common(component_dev, master_dev,
						    data, 20);
}

static void component_framework_test_unbind_common(struct device *component_dev,
						   struct device *master_dev,
						   void *data,
						   unsigned int label)
{
	struct component_framework_test_component *component = container_of(
		component_dev, struct component_framework_test_component, dev);
	struct component_framework_test_master *master = container_of(
		master_dev, struct component_framework_test_master, dev);

	if (data != master)
		return;
	if (master->unbind_count < COMPONENT_FRAMEWORK_TEST_STEPS)
		master->unbind_order[master->unbind_count] = label;
	master->unbind_count++;
	component->unbind_calls++;
	component->bound = false;
}

static void component_framework_test_unbind_first(struct device *component_dev,
						  struct device *master_dev,
						  void *data)
{
	struct component_framework_test_component *component = container_of(
		component_dev, struct component_framework_test_component, dev);

	component_framework_test_unbind_common(component_dev, master_dev, data,
					       component->index);
}

static void
component_framework_test_unbind_typed_one(struct device *component_dev,
					  struct device *master_dev, void *data)
{
	component_framework_test_unbind_common(component_dev, master_dev, data,
					       10);
}

static void
component_framework_test_unbind_typed_two(struct device *component_dev,
					  struct device *master_dev, void *data)
{
	component_framework_test_unbind_common(component_dev, master_dev, data,
					       20);
}

static const struct component_ops component_framework_test_component_ops = {
	.bind = component_framework_test_bind_first,
	.unbind = component_framework_test_unbind_first,
};

static const struct component_ops component_framework_test_typed_one_ops = {
	.bind = component_framework_test_bind_typed_one,
	.unbind = component_framework_test_unbind_typed_one,
};

static const struct component_ops component_framework_test_typed_two_ops = {
	.bind = component_framework_test_bind_typed_two,
	.unbind = component_framework_test_unbind_typed_two,
};

static int component_framework_test_master_bind(struct device *master_dev)
{
	struct component_framework_test_master *master = container_of(
		master_dev, struct component_framework_test_master, dev);

	master->master_bind_calls++;
	return component_bind_all(master_dev, master);
}

static void component_framework_test_master_unbind(struct device *master_dev)
{
	struct component_framework_test_master *master = container_of(
		master_dev, struct component_framework_test_master, dev);

	master->master_unbind_calls++;
	component_unbind_all(master_dev, master);
}

static const struct component_master_ops component_framework_test_master_ops = {
	.bind = component_framework_test_master_bind,
	.unbind = component_framework_test_master_unbind,
};

static void component_framework_test_cleanup(
	struct component_framework_test_context *context)
{
	if (context->master_added) {
		component_master_del(&context->master.dev,
				     &component_framework_test_master_ops);
		context->master_added = false;
	}
	if (context->first_added) {
		component_del(&context->first.dev,
			      &component_framework_test_component_ops);
		context->first_added = false;
	}
	if (context->second_added) {
		component_del(&context->second.dev,
			      &component_framework_test_component_ops);
		context->second_added = false;
	}
	component_framework_test_put_components(context);
	component_framework_test_put_master(context);
}

static void component_framework_test_release_match(struct device *parent,
						   void *data)
{
	struct component_framework_test_release *release = data;

	atomic_inc(&release->calls);
}

static int component_framework_test_compare_typed(struct device *dev,
						  int subcomponent, void *data)
{
	const struct component_framework_test_typed_key *key = data;

	return dev == key->dev && subcomponent == key->subcomponent;
}

static int component_framework_test_setup_bound(
	struct component_framework_test_context *context)
{
	int ret;

	memset(context, 0, sizeof(*context));
	ret = component_framework_test_init_master(&context->master,
						   "kunit-component-master");
	if (ret)
		return ret;
	context->master_initialized = true;
	ret = component_framework_test_init_component(
		&context->first, "kunit-component-first", 0);
	if (ret)
		return ret;
	context->first_initialized = true;
	ret = component_framework_test_init_component(
		&context->second, "kunit-component-second", 1);
	if (ret)
		return ret;
	context->second_initialized = true;

	ret = component_add(&context->first.dev,
			    &component_framework_test_component_ops);
	if (ret)
		return ret;
	context->first_added = true;
	ret = component_add(&context->second.dev,
			    &component_framework_test_component_ops);
	if (ret)
		return ret;
	context->second_added = true;

	component_match_add(&context->master.dev, &context->match,
			    component_compare_dev, &context->first.dev);
	component_match_add(&context->master.dev, &context->match,
			    component_compare_dev, &context->second.dev);
	if (IS_ERR(context->match))
		return PTR_ERR(context->match);

	ret = component_master_add_with_match(
		&context->master.dev, &component_framework_test_master_ops,
		context->match);
	if (ret)
		return ret;
	context->master_added = true;
	return 0;
}

static void component_framework_test_match_lifecycle(struct kunit *test)
{
	struct component_framework_test_release release;
	struct component_framework_test_master master;
	struct component_match *match = NULL;
	unsigned int index;
	int ret;

	ret = component_framework_test_init_master(&master,
						   "kunit-component-match");
	KUNIT_ASSERT_EQ(test, 0, ret);
	atomic_set(&release.calls, 0);

	for (index = 0; index < 17; index++)
		component_match_add_release(
			&master.dev, &match,
			component_framework_test_release_match,
			component_compare_dev, &release);

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(match));
	KUNIT_EXPECT_EQ(test, 17, match->num);
	KUNIT_EXPECT_EQ(test, 32, match->alloc);
	for (index = 0; index < match->num; index++) {
		KUNIT_EXPECT_TRUE(test, match->compare[index].compare ==
						component_compare_dev);
		KUNIT_EXPECT_PTR_EQ(test, &release, match->compare[index].data);
	}

	put_device(&master.dev);
	KUNIT_EXPECT_EQ(test, 17, atomic_read(&release.calls));
}

static void component_framework_test_master_lifecycle(struct kunit *test)
{
	struct component_framework_test_context *context;
	int ret;

	context = kunit_kzalloc(test, sizeof(*context), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, context);
	ret = component_framework_test_setup_bound(context);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, context->master.master_bind_calls);
	KUNIT_EXPECT_EQ(test, 2, context->master.bind_count);
	KUNIT_EXPECT_EQ(test, 0, context->master.bind_order[0]);
	KUNIT_EXPECT_EQ(test, 1, context->master.bind_order[1]);
	KUNIT_EXPECT_EQ(test, 1, context->first.bind_calls);
	KUNIT_EXPECT_EQ(test, 1, context->second.bind_calls);
	KUNIT_EXPECT_TRUE(test, context->first.bound);
	KUNIT_EXPECT_TRUE(test, context->second.bound);
	KUNIT_EXPECT_TRUE(test, component_master_is_bound(
					&context->master.dev,
					&component_framework_test_master_ops));

	component_master_del(&context->master.dev,
			     &component_framework_test_master_ops);
	context->master_added = false;
	KUNIT_EXPECT_EQ(test, 1, context->master.master_unbind_calls);
	KUNIT_EXPECT_EQ(test, 2, context->master.unbind_count);
	KUNIT_EXPECT_EQ(test, 1, context->master.unbind_order[0]);
	KUNIT_EXPECT_EQ(test, 0, context->master.unbind_order[1]);
	KUNIT_EXPECT_FALSE(test, context->first.bound);
	KUNIT_EXPECT_FALSE(test, context->second.bound);
	KUNIT_EXPECT_FALSE(test, component_master_is_bound(
					 &context->master.dev,
					 &component_framework_test_master_ops));

	component_framework_test_cleanup(context);
	KUNIT_EXPECT_EQ(test, 1, context->first.unbind_calls);
	KUNIT_EXPECT_EQ(test, 1, context->second.unbind_calls);
}

static void component_framework_test_incomplete(struct kunit *test)
{
	struct component_framework_test_context *context;
	int ret;

	context = kunit_kzalloc(test, sizeof(*context), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, context);
	ret = component_framework_test_init_master(
		&context->master, "kunit-component-incomplete-master");
	KUNIT_ASSERT_EQ(test, 0, ret);
	context->master_initialized = true;
	ret = component_framework_test_init_component(
		&context->first, "kunit-component-incomplete-first", 0);
	KUNIT_ASSERT_EQ(test, 0, ret);
	context->first_initialized = true;
	ret = component_framework_test_init_component(
		&context->second, "kunit-component-incomplete-second", 1);
	KUNIT_ASSERT_EQ(test, 0, ret);
	context->second_initialized = true;

	KUNIT_ASSERT_EQ(test, 0,
			component_add(&context->first.dev,
				      &component_framework_test_component_ops));
	context->first_added = true;
	component_match_add(&context->master.dev, &context->match,
			    component_compare_dev, &context->first.dev);
	component_match_add(&context->master.dev, &context->match,
			    component_compare_dev, &context->second.dev);
	KUNIT_ASSERT_FALSE(test, IS_ERR(context->match));
	KUNIT_ASSERT_EQ(test, 0,
			component_master_add_with_match(
				&context->master.dev,
				&component_framework_test_master_ops,
				context->match));
	context->master_added = true;
	KUNIT_EXPECT_FALSE(test, component_master_is_bound(
					 &context->master.dev,
					 &component_framework_test_master_ops));
	KUNIT_EXPECT_EQ(test, 0, context->master.master_bind_calls);

	KUNIT_ASSERT_EQ(test, 0,
			component_add(&context->second.dev,
				      &component_framework_test_component_ops));
	context->second_added = true;
	KUNIT_EXPECT_TRUE(test, component_master_is_bound(
					&context->master.dev,
					&component_framework_test_master_ops));
	KUNIT_EXPECT_EQ(test, 1, context->master.master_bind_calls);
	KUNIT_EXPECT_EQ(test, 2, context->master.bind_count);

	component_framework_test_cleanup(context);
}

static void component_framework_test_bind_rollback(struct kunit *test)
{
	struct component_framework_test_context *context;
	int ret;

	context = kunit_kzalloc(test, sizeof(*context), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, context);
	ret = component_framework_test_init_master(
		&context->master, "kunit-component-rollback-master");
	KUNIT_ASSERT_EQ(test, 0, ret);
	context->master_initialized = true;
	ret = component_framework_test_init_component(
		&context->first, "kunit-component-rollback-first", 0);
	KUNIT_ASSERT_EQ(test, 0, ret);
	context->first_initialized = true;
	ret = component_framework_test_init_component(
		&context->second, "kunit-component-rollback-second", 1);
	KUNIT_ASSERT_EQ(test, 0, ret);
	context->second_initialized = true;
	context->second.bind_result = -EIO;

	KUNIT_ASSERT_EQ(test, 0,
			component_add(&context->first.dev,
				      &component_framework_test_component_ops));
	context->first_added = true;
	KUNIT_ASSERT_EQ(test, 0,
			component_add(&context->second.dev,
				      &component_framework_test_component_ops));
	context->second_added = true;
	component_match_add(&context->master.dev, &context->match,
			    component_compare_dev, &context->first.dev);
	component_match_add(&context->master.dev, &context->match,
			    component_compare_dev, &context->second.dev);
	KUNIT_ASSERT_FALSE(test, IS_ERR(context->match));

	ret = component_master_add_with_match(
		&context->master.dev, &component_framework_test_master_ops,
		context->match);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_EQ(test, 1, context->master.master_bind_calls);
	KUNIT_EXPECT_EQ(test, 0, context->master.master_unbind_calls);
	KUNIT_EXPECT_EQ(test, 2, context->master.bind_count);
	KUNIT_EXPECT_EQ(test, 1, context->master.unbind_count);
	KUNIT_EXPECT_EQ(test, 0, context->master.unbind_order[0]);
	KUNIT_EXPECT_FALSE(test, context->first.bound);
	KUNIT_EXPECT_FALSE(test, context->second.bound);

	context->master.master_bind_calls = 0;
	context->master.master_unbind_calls = 0;
	context->master.bind_count = 0;
	context->master.unbind_count = 0;
	context->first.bind_calls = 0;
	context->first.unbind_calls = 0;
	context->second.bind_calls = 0;
	context->second.unbind_calls = 0;
	context->second.bind_result = 0;

	ret = component_master_add_with_match(
		&context->master.dev, &component_framework_test_master_ops,
		context->match);
	KUNIT_EXPECT_EQ(test, 0, ret);
	context->master_added = !ret;
	KUNIT_EXPECT_TRUE(test, component_master_is_bound(
					&context->master.dev,
					&component_framework_test_master_ops));
	KUNIT_EXPECT_EQ(test, 2, context->master.bind_count);
	KUNIT_EXPECT_EQ(test, 0, context->master.bind_order[0]);
	KUNIT_EXPECT_EQ(test, 1, context->master.bind_order[1]);

	component_framework_test_cleanup(context);
}

static void component_framework_test_typed_duplicates(struct kunit *test)
{
	struct component_framework_test_typed_key keys[2];
	struct component_framework_test_master *master;
	struct component_framework_test_component *component;
	struct component_match *match = NULL;
	int ret;

	master = kunit_kzalloc(test, sizeof(*master), GFP_KERNEL);
	component = kunit_kzalloc(test, sizeof(*component), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, master);
	KUNIT_ASSERT_NOT_NULL(test, component);
	KUNIT_ASSERT_EQ(test, 0,
			component_framework_test_init_master(
				master, "kunit-component-typed-master"));
	ret = component_framework_test_init_component(
		component, "kunit-component-typed", 0);
	if (ret) {
		put_device(&master->dev);
		KUNIT_FAIL(test, "failed to initialize typed component: %d",
			   ret);
		return;
	}
	keys[0].dev = &component->dev;
	keys[0].subcomponent = 1;
	keys[1].dev = &component->dev;
	keys[1].subcomponent = 2;

	ret = component_add_typed(&component->dev,
				  &component_framework_test_typed_one_ops, 1);
	if (ret) {
		KUNIT_FAIL(test, "failed to add first typed component: %d",
			   ret);
		return;
	}
	ret = component_add_typed(&component->dev,
				  &component_framework_test_typed_two_ops, 2);
	if (ret) {
		component_del(&component->dev,
			      &component_framework_test_typed_one_ops);
		put_device(&component->dev);
		put_device(&master->dev);
		KUNIT_FAIL(test, "failed to add second typed component: %d",
			   ret);
		return;
	}

	component_match_add_typed(&master->dev, &match,
				  component_framework_test_compare_typed,
				  &keys[0]);
	component_match_add_typed(&master->dev, &match,
				  component_framework_test_compare_typed,
				  &keys[0]);
	component_match_add_typed(&master->dev, &match,
				  component_framework_test_compare_typed,
				  &keys[1]);
	KUNIT_ASSERT_FALSE(test, IS_ERR(match));

	ret = component_master_add_with_match(
		&master->dev, &component_framework_test_master_ops, match);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, match->compare[1].duplicate);
	KUNIT_EXPECT_PTR_EQ(test, match->compare[0].component,
			    match->compare[1].component);
	KUNIT_EXPECT_FALSE(test, match->compare[0].component ==
					 match->compare[2].component);
	KUNIT_EXPECT_EQ(test, 2, master->bind_count);
	KUNIT_EXPECT_EQ(test, 10, master->bind_order[0]);
	KUNIT_EXPECT_EQ(test, 20, master->bind_order[1]);
	KUNIT_EXPECT_EQ(test, 2, component->bind_calls);

	component_master_del(&master->dev,
			     &component_framework_test_master_ops);
	component_del(&component->dev, &component_framework_test_typed_one_ops);
	component_del(&component->dev, &component_framework_test_typed_two_ops);
	KUNIT_EXPECT_EQ(test, 2, master->unbind_count);
	KUNIT_EXPECT_EQ(test, 20, master->unbind_order[0]);
	KUNIT_EXPECT_EQ(test, 10, master->unbind_order[1]);
	KUNIT_EXPECT_EQ(test, 2, component->unbind_calls);
	put_device(&component->dev);
	put_device(&master->dev);
}

static void component_framework_test_forced_remove(struct kunit *test)
{
	struct component_framework_test_context *context;
	int ret;

	context = kunit_kzalloc(test, sizeof(*context), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, context);
	ret = component_framework_test_setup_bound(context);
	KUNIT_ASSERT_EQ(test, 0, ret);

	component_del(&context->first.dev,
		      &component_framework_test_component_ops);
	context->first_added = false;
	KUNIT_EXPECT_EQ(test, 1, context->master.master_unbind_calls);
	KUNIT_EXPECT_EQ(test, 2, context->master.unbind_count);
	KUNIT_EXPECT_EQ(test, 1, context->master.unbind_order[0]);
	KUNIT_EXPECT_EQ(test, 0, context->master.unbind_order[1]);
	KUNIT_EXPECT_FALSE(test, component_master_is_bound(
					 &context->master.dev,
					 &component_framework_test_master_ops));

	context->master.master_bind_calls = 0;
	context->master.bind_count = 0;
	context->master.unbind_count = 0;
	context->first.bind_calls = 0;
	context->first.unbind_calls = 0;
	context->second.bind_calls = 0;
	context->second.unbind_calls = 0;

	KUNIT_ASSERT_EQ(test, 0,
			component_add(&context->first.dev,
				      &component_framework_test_component_ops));
	context->first_added = true;
	KUNIT_EXPECT_TRUE(test, component_master_is_bound(
					&context->master.dev,
					&component_framework_test_master_ops));
	KUNIT_EXPECT_EQ(test, 1, context->master.master_bind_calls);
	KUNIT_EXPECT_EQ(test, 2, context->master.bind_count);
	KUNIT_EXPECT_EQ(test, 0, context->master.bind_order[0]);
	KUNIT_EXPECT_EQ(test, 1, context->master.bind_order[1]);
	KUNIT_EXPECT_EQ(test, 1, context->first.bind_calls);
	KUNIT_EXPECT_EQ(test, 1, context->second.bind_calls);

	component_framework_test_cleanup(context);
}

static void component_framework_test_worker(struct work_struct *work)
{
	struct component_framework_test_worker *worker = container_of(
		work, struct component_framework_test_worker, work);
	unsigned int iteration;

	for (iteration = 0; iteration < COMPONENT_FRAMEWORK_TEST_ITERATIONS;
	     iteration++) {
		struct component_framework_test_master *master = NULL;
		struct component_framework_test_component *component = NULL;
		struct component_match *match = NULL;
		char master_name[48];
		char component_name[48];
		bool master_added = false;
		bool component_added = false;
		bool master_initialized = false;
		bool component_initialized = false;
		int ret;

		snprintf(master_name, sizeof(master_name),
			 "kunit-component-master-%u-%u", worker->index,
			 iteration);
		snprintf(component_name, sizeof(component_name),
			 "kunit-component-device-%u-%u", worker->index,
			 iteration);
		master = kzalloc_obj(*master);
		component = kzalloc_obj(*component);
		if (!master || !component) {
			worker->error = -ENOMEM;
			goto out;
		}
		ret = component_framework_test_init_master(master, master_name);
		if (ret) {
			worker->error = ret;
			goto out;
		}
		master_initialized = true;
		ret = component_framework_test_init_component(
			component, component_name, worker->index);
		if (ret) {
			worker->error = ret;
			goto out;
		}
		component_initialized = true;

		ret = component_add(&component->dev,
				    &component_framework_test_component_ops);
		if (ret) {
			worker->error = ret;
			goto out;
		}
		component_added = true;
		component_match_add(&master->dev, &match, component_compare_dev,
				    &component->dev);
		if (IS_ERR(match)) {
			worker->error = PTR_ERR(match);
			goto out;
		}
		ret = component_master_add_with_match(
			&master->dev, &component_framework_test_master_ops,
			match);
		if (ret) {
			worker->error = ret;
			goto out;
		}
		master_added = true;
		if (!component_master_is_bound(
			    &master->dev,
			    &component_framework_test_master_ops)) {
			worker->error = -EUCLEAN;
			goto out;
		}
		component_master_del(&master->dev,
				     &component_framework_test_master_ops);
		master_added = false;
		component_del(&component->dev,
			      &component_framework_test_component_ops);
		component_added = false;
out:
		if (master_added)
			component_master_del(
				&master->dev,
				&component_framework_test_master_ops);
		if (component_added)
			component_del(&component->dev,
				      &component_framework_test_component_ops);
		if (component_initialized)
			put_device(&component->dev);
		if (master_initialized)
			put_device(&master->dev);
		kfree(component);
		kfree(master);
		if (worker->error)
			break;
	}
	complete(&worker->done);
}

static void component_framework_test_concurrent(struct kunit *test)
{
	struct component_framework_test_worker *workers;
	unsigned int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	workers = kunit_kcalloc(test, COMPONENT_FRAMEWORK_TEST_WORKERS,
				sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	for (index = 0; index < COMPONENT_FRAMEWORK_TEST_WORKERS; index++) {
		workers[index].index = index;
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work,
			  component_framework_test_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}

	for (index = 0; index < COMPONENT_FRAMEWORK_TEST_WORKERS; index++) {
		unsigned long timeout =
			msecs_to_jiffies(COMPONENT_FRAMEWORK_TEST_TIMEOUT_MS);

		KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
						&workers[index].done, timeout));
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
	}
}

#ifdef CONFIG_RUST_COMPONENT_FRAMEWORK_STATE
static void component_framework_test_expect_failure(struct kunit *test,
						    unsigned int *consumed)
{
	(*consumed)++;
	KUNIT_EXPECT_EQ(test, *consumed,
			rust_component_framework_state_test_failure_count());
}

static void component_framework_test_failure_recovery(struct kunit *test)
{
	struct component_framework_test_master *master;
	struct component_framework_test_component *first;
	struct component_framework_test_context *context;
	struct component_match *match;
	unsigned int consumed = 0;
	int ret;

	master = kunit_kzalloc(test, sizeof(*master), GFP_KERNEL);
	first = kunit_kzalloc(test, sizeof(*first), GFP_KERNEL);
	context = kunit_kzalloc(test, sizeof(*context), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, master);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, context);
	rust_component_framework_state_test_reset();

	/* Match allocation, growth, and entry publication. */
	ret = component_framework_test_init_master(
		master, "kunit-component-failure-match");
	KUNIT_ASSERT_EQ(test, 0, ret);
	rust_component_framework_state_test_fail_next(
		RUST_COMPONENT_FRAMEWORK_TEST_MATCH_ALLOC);
	match = NULL;
	component_match_add_release(&master->dev, &match, NULL,
				    component_compare_dev, NULL);
	KUNIT_ASSERT_TRUE(test, IS_ERR(match));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(match));
	component_framework_test_expect_failure(test, &consumed);
	match = NULL;
	component_match_add_release(&master->dev, &match, NULL,
				    component_compare_dev, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(match));
	put_device(&master->dev);

	ret = component_framework_test_init_master(
		master, "kunit-component-failure-resize");
	KUNIT_ASSERT_EQ(test, 0, ret);
	rust_component_framework_state_test_fail_next(
		RUST_COMPONENT_FRAMEWORK_TEST_MATCH_RESIZE);
	match = NULL;
	component_match_add_release(&master->dev, &match, NULL,
				    component_compare_dev, NULL);
	KUNIT_ASSERT_TRUE(test, IS_ERR(match));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(match));
	component_framework_test_expect_failure(test, &consumed);
	match = NULL;
	component_match_add_release(&master->dev, &match, NULL,
				    component_compare_dev, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(match));
	put_device(&master->dev);

	ret = component_framework_test_init_master(
		master, "kunit-component-failure-entry");
	KUNIT_ASSERT_EQ(test, 0, ret);
	rust_component_framework_state_test_fail_next(
		RUST_COMPONENT_FRAMEWORK_TEST_MATCH_ENTRY);
	match = NULL;
	component_match_add_release(&master->dev, &match, NULL,
				    component_compare_dev, NULL);
	KUNIT_ASSERT_TRUE(test, IS_ERR(match));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(match));
	component_framework_test_expect_failure(test, &consumed);
	match = NULL;
	component_match_add_release(&master->dev, &match, NULL,
				    component_compare_dev, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(match));
	put_device(&master->dev);

	/* Aggregate allocation, publication, and master search. */
	for (unsigned int stage = RUST_COMPONENT_FRAMEWORK_TEST_AGGREGATE_ALLOC;
	     stage <= RUST_COMPONENT_FRAMEWORK_TEST_MASTER_SEARCH; stage++) {
		char name[48];

		snprintf(name, sizeof(name),
			 "kunit-component-failure-master-%u", stage);
		ret = component_framework_test_init_master(master, name);
		KUNIT_ASSERT_EQ(test, 0, ret);
		match = NULL;
		component_match_add_release(&master->dev, &match, NULL,
					    component_compare_dev, NULL);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(match));
		rust_component_framework_state_test_fail_next(stage);
		ret = component_master_add_with_match(
			&master->dev, &component_framework_test_master_ops,
			match);
		KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
		component_framework_test_expect_failure(test, &consumed);
		ret = component_master_add_with_match(
			&master->dev, &component_framework_test_master_ops,
			match);
		KUNIT_EXPECT_EQ(test, 0, ret);
		component_master_del(&master->dev,
				     &component_framework_test_master_ops);
		put_device(&master->dev);
	}

	/* Master devres-group and callback failure. */
	for (unsigned int stage = RUST_COMPONENT_FRAMEWORK_TEST_MASTER_GROUP;
	     stage <= RUST_COMPONENT_FRAMEWORK_TEST_MASTER_BIND; stage++) {
		char component_name[48];
		char master_name[48];

		snprintf(component_name, sizeof(component_name),
			 "kunit-component-failure-ready-%u", stage);
		snprintf(master_name, sizeof(master_name),
			 "kunit-component-failure-ready-master-%u", stage);
		ret = component_framework_test_init_component(
			first, component_name, 0);
		KUNIT_ASSERT_EQ(test, 0, ret);
		ret = component_framework_test_init_master(master, master_name);
		KUNIT_ASSERT_EQ(test, 0, ret);
		KUNIT_ASSERT_EQ(
			test, 0,
			component_add(&first->dev,
				      &component_framework_test_component_ops));
		match = NULL;
		component_match_add_release(&master->dev, &match, NULL,
					    component_compare_dev, &first->dev);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(match));
		rust_component_framework_state_test_fail_next(stage);
		ret = component_master_add_with_match(
			&master->dev, &component_framework_test_master_ops,
			match);
		KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
		component_framework_test_expect_failure(test, &consumed);
		KUNIT_EXPECT_FALSE(
			test, component_master_is_bound(
				      &master->dev,
				      &component_framework_test_master_ops));
		ret = component_master_add_with_match(
			&master->dev, &component_framework_test_master_ops,
			match);
		KUNIT_EXPECT_EQ(test, 0, ret);
		KUNIT_EXPECT_TRUE(
			test, component_master_is_bound(
				      &master->dev,
				      &component_framework_test_master_ops));
		component_master_del(&master->dev,
				     &component_framework_test_master_ops);
		component_del(&first->dev,
			      &component_framework_test_component_ops);
		put_device(&master->dev);
		put_device(&first->dev);
	}

	/* Component allocation, list insertion, and master traversal. */
	for (unsigned int stage = RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_ALLOC;
	     stage <= RUST_COMPONENT_FRAMEWORK_TEST_MASTER_TRY; stage++) {
		char name[48];

		snprintf(name, sizeof(name), "kunit-component-failure-add-%u",
			 stage);
		ret = component_framework_test_init_component(first, name, 0);
		KUNIT_ASSERT_EQ(test, 0, ret);
		rust_component_framework_state_test_fail_next(stage);
		ret = component_add(&first->dev,
				    &component_framework_test_component_ops);
		KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
		component_framework_test_expect_failure(test, &consumed);
		ret = component_add(&first->dev,
				    &component_framework_test_component_ops);
		KUNIT_EXPECT_EQ(test, 0, ret);
		component_del(&first->dev,
			      &component_framework_test_component_ops);
		put_device(&first->dev);
	}

	/* Parent group, device group, and component callback failure. */
	for (unsigned int stage = RUST_COMPONENT_FRAMEWORK_TEST_PARENT_GROUP;
	     stage <= RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_BIND; stage++) {
		char component_name[48];
		char master_name[48];

		snprintf(component_name, sizeof(component_name),
			 "kunit-component-failure-bind-%u", stage);
		snprintf(master_name, sizeof(master_name),
			 "kunit-component-failure-bind-master-%u", stage);
		ret = component_framework_test_init_component(
			first, component_name, 0);
		KUNIT_ASSERT_EQ(test, 0, ret);
		ret = component_framework_test_init_master(master, master_name);
		KUNIT_ASSERT_EQ(test, 0, ret);
		match = NULL;
		component_match_add_release(&master->dev, &match, NULL,
					    component_compare_dev, &first->dev);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(match));
		ret = component_master_add_with_match(
			&master->dev, &component_framework_test_master_ops,
			match);
		KUNIT_ASSERT_EQ(test, 0, ret);
		KUNIT_ASSERT_FALSE(
			test, component_master_is_bound(
				      &master->dev,
				      &component_framework_test_master_ops));

		rust_component_framework_state_test_fail_next(stage);
		ret = component_add(&first->dev,
				    &component_framework_test_component_ops);
		KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
		component_framework_test_expect_failure(test, &consumed);
		KUNIT_EXPECT_FALSE(
			test, component_master_is_bound(
				      &master->dev,
				      &component_framework_test_master_ops));
		ret = component_add(&first->dev,
				    &component_framework_test_component_ops);
		KUNIT_EXPECT_EQ(test, 0, ret);
		KUNIT_EXPECT_TRUE(
			test, component_master_is_bound(
				      &master->dev,
				      &component_framework_test_master_ops));
		component_del(&first->dev,
			      &component_framework_test_component_ops);
		component_master_del(&master->dev,
				     &component_framework_test_master_ops);
		put_device(&master->dev);
		put_device(&first->dev);
	}

	/* Master unbind and component unbind failure. */
	for (unsigned int stage = RUST_COMPONENT_FRAMEWORK_TEST_MASTER_UNBIND;
	     stage <= RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_UNBIND; stage++) {
		ret = component_framework_test_setup_bound(context);
		KUNIT_ASSERT_EQ(test, 0, ret);
		rust_component_framework_state_test_fail_next(stage);
		component_master_del(&context->master.dev,
				     &component_framework_test_master_ops);
		KUNIT_EXPECT_TRUE(
			test, component_master_is_bound(
				      &context->master.dev,
				      &component_framework_test_master_ops));
		KUNIT_EXPECT_TRUE(test, context->first.bound);
		KUNIT_EXPECT_TRUE(test, context->second.bound);
		component_framework_test_expect_failure(test, &consumed);
		component_master_del(&context->master.dev,
				     &component_framework_test_master_ops);
		context->master_added = false;
		KUNIT_EXPECT_FALSE(
			test, component_master_is_bound(
				      &context->master.dev,
				      &component_framework_test_master_ops));
		component_framework_test_cleanup(context);
	}

	/* Component match removal and final component release. */
	for (unsigned int stage =
		     RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_REMOVE;
	     stage <= RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_FREE; stage++) {
		ret = component_framework_test_setup_bound(context);
		KUNIT_ASSERT_EQ(test, 0, ret);
		rust_component_framework_state_test_fail_next(stage);
		component_del(&context->first.dev,
			      &component_framework_test_component_ops);
		KUNIT_EXPECT_FALSE(
			test, component_master_is_bound(
				      &context->master.dev,
				      &component_framework_test_master_ops));
		component_framework_test_expect_failure(test, &consumed);
		component_del(&context->first.dev,
			      &component_framework_test_component_ops);
		context->first_added = false;
		component_framework_test_cleanup(context);
	}

	KUNIT_EXPECT_EQ(test, 18, consumed);
	rust_component_framework_state_test_reset();
}

static const unsigned int component_framework_test_expected_trace[] = {
	RUST_COMPONENT_FRAMEWORK_TEST_MATCH_ALLOC,
	RUST_COMPONENT_FRAMEWORK_TEST_MATCH_RESIZE,
	RUST_COMPONENT_FRAMEWORK_TEST_MATCH_ENTRY,
	RUST_COMPONENT_FRAMEWORK_TEST_MATCH_RESIZE,
	RUST_COMPONENT_FRAMEWORK_TEST_AGGREGATE_ALLOC,
	RUST_COMPONENT_FRAMEWORK_TEST_AGGREGATE_PUBLISH,
	RUST_COMPONENT_FRAMEWORK_TEST_MASTER_SEARCH,
	RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_ALLOC,
	RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_ADD,
	RUST_COMPONENT_FRAMEWORK_TEST_MASTER_TRY,
	RUST_COMPONENT_FRAMEWORK_TEST_MASTER_SEARCH,
	RUST_COMPONENT_FRAMEWORK_TEST_MASTER_GROUP,
	RUST_COMPONENT_FRAMEWORK_TEST_MASTER_BIND,
	RUST_COMPONENT_FRAMEWORK_TEST_PARENT_GROUP,
	RUST_COMPONENT_FRAMEWORK_TEST_DEVICE_GROUP,
	RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_BIND,
	RUST_COMPONENT_FRAMEWORK_TEST_MASTER_UNBIND,
	RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_UNBIND,
	RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_REMOVE,
	RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_FREE,
};

static const unsigned int component_framework_test_expected_counts
	[RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_FREE + 1] = {
		1, 2, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
	};

static void component_framework_test_trace(struct kunit *test)
{
	struct component_framework_test_master *master;
	struct component_framework_test_component *component;
	struct component_match *match = NULL;
	unsigned int index;
	int ret;

	rust_component_framework_state_test_reset();
	rust_component_framework_state_test_capture(true);
	master = kunit_kzalloc(test, sizeof(*master), GFP_KERNEL);
	component = kunit_kzalloc(test, sizeof(*component), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, master);
	KUNIT_ASSERT_NOT_NULL(test, component);
	ret = component_framework_test_init_master(
		master, "kunit-component-trace-master");
	KUNIT_ASSERT_EQ(test, 0, ret);
	ret = component_framework_test_init_component(
		component, "kunit-component-trace-device", 0);
	if (ret) {
		put_device(&master->dev);
		KUNIT_FAIL(test, "failed to initialize trace component: %d",
			   ret);
		return;
	}

	component_match_add_release(&master->dev, &match, NULL,
				    component_compare_dev, &component->dev);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(match));
	KUNIT_ASSERT_EQ(test, 0,
			component_master_add_with_match(
				&master->dev,
				&component_framework_test_master_ops, match));
	KUNIT_ASSERT_EQ(test, 0,
			component_add(&component->dev,
				      &component_framework_test_component_ops));
	component_del(&component->dev, &component_framework_test_component_ops);
	component_master_del(&master->dev,
			     &component_framework_test_master_ops);
	put_device(&component->dev);
	put_device(&master->dev);

	KUNIT_EXPECT_EQ(test,
			ARRAY_SIZE(component_framework_test_expected_trace),
			rust_component_framework_state_test_trace_count());
	for (index = 0;
	     index < ARRAY_SIZE(component_framework_test_expected_trace);
	     index++)
		KUNIT_EXPECT_EQ(
			test, component_framework_test_expected_trace[index],
			rust_component_framework_state_test_trace_at(index));
	for (index = 0;
	     index < ARRAY_SIZE(component_framework_test_expected_counts);
	     index++)
		KUNIT_EXPECT_EQ(
			test, component_framework_test_expected_counts[index],
			rust_component_framework_state_test_count(index));
	rust_component_framework_state_test_reset();
}
#endif

static struct kunit_case component_framework_state_test_cases[] = {
	KUNIT_CASE(component_framework_test_match_lifecycle),
	KUNIT_CASE(component_framework_test_master_lifecycle),
	KUNIT_CASE(component_framework_test_incomplete),
	KUNIT_CASE(component_framework_test_bind_rollback),
	KUNIT_CASE(component_framework_test_typed_duplicates),
	KUNIT_CASE(component_framework_test_forced_remove),
	KUNIT_CASE(component_framework_test_concurrent),
#ifdef CONFIG_RUST_COMPONENT_FRAMEWORK_STATE
	KUNIT_CASE(component_framework_test_failure_recovery),
	KUNIT_CASE(component_framework_test_trace),
#endif
	{}
};

static struct kunit_suite component_framework_state_test_suite = {
	.name = "component_framework_state",
	.test_cases = component_framework_state_test_cases,
};

kunit_test_suite(component_framework_state_test_suite);
