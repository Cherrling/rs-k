// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/container_of.h>
#include <linux/device-uevent-state-rust.h>
#include <linux/errno.h>
#include <linux/kdev_t.h>
#include <linux/kthread.h>
#include <linux/slab.h>
#include <linux/smp.h>
#include <linux/string.h>
#include <linux/uidgid.h>

#ifdef CONFIG_NET
#include <linux/netdevice.h>
#include <net/net_namespace.h>
#endif

#define UEVENT_TEST_MAX_ENTRIES 32
#define UEVENT_TEST_ENTRY_LEN 160
#define UEVENT_TEST_MAX_ORDER 16

struct uevent_test_observation {
	atomic_t callback_count;
	int count;
	char entries[UEVENT_TEST_MAX_ENTRIES][UEVENT_TEST_ENTRY_LEN];
	int order[UEVENT_TEST_MAX_ORDER];
	int order_count;
};

struct uevent_test_object {
	struct kobject kobj;
	struct kobject parent;
	struct kobject grandparent;
	struct kset kset;
	struct uevent_test_observation obs;
	char name[64];
	char parent_name[64];
	char grandparent_name[64];
	char kset_name[64];
	char subsystem[64];
	int filter_result;
	int event_result;
	bool capture_env;
	bool add_modalias;
};

struct device_uevent_test_context {
	struct device dev;
	struct device_driver driver;
	void *bus_data;
	struct class class;
	struct kset kset;
	struct uevent_test_observation obs;
	char kset_name[64];
	int bus_result;
	int class_result;
	int type_result;
	int order[UEVENT_TEST_MAX_ORDER];
	int order_count;
	bool bus_registered;
	bool type_devnode;
	bool class_devnode;
};

struct uevent_test_worker {
	struct uevent_test_object object;
	struct task_struct *task;
	struct completion done;
	bool failed;
};

static void event_snapshot(struct uevent_test_object *object,
			   struct kobj_uevent_env *env)
{
	int index;

	atomic_inc(&object->obs.callback_count);
	if (!object->capture_env)
		return;

	object->obs.count = min_t(int, env->envp_idx, UEVENT_TEST_MAX_ENTRIES);
	for (index = 0; index < object->obs.count; index++)
		strscpy(object->obs.entries[index], env->envp[index],
			UEVENT_TEST_ENTRY_LEN);
}

static int event_filter_callback(const struct kobject *kobj)
{
	struct uevent_test_object *object;

	object = container_of(kobj, struct uevent_test_object, kobj);
	return object->filter_result;
}

static const char *event_name_callback(const struct kobject *kobj)
{
	struct uevent_test_object *object;

	object = container_of(kobj, struct uevent_test_object, kobj);
	if (!object->subsystem[0])
		return NULL;
	return object->subsystem;
}

static int event_uevent_callback(const struct kobject *kobj,
				 struct kobj_uevent_env *env)
{
	struct uevent_test_object *object;

	object = container_of(kobj, struct uevent_test_object, kobj);
	if (object->add_modalias && add_uevent_var(env, "MODALIAS=test") != 0)
		object->event_result = -ENOMEM;
	event_snapshot(object, env);
	return object->event_result;
}

static const struct kset_uevent_ops event_test_ops = {
	.filter = event_filter_callback,
	.name = event_name_callback,
	.uevent = event_uevent_callback,
};

static void init_event_object(struct uevent_test_object *object,
			      const char *name, const char *kset_name)
{
	memset(object, 0, sizeof(*object));
	atomic_set(&object->obs.callback_count, 0);
	snprintf(object->name, sizeof(object->name), "%s", name);
	snprintf(object->parent_name, sizeof(object->parent_name), "%s-parent",
		 name);
	snprintf(object->grandparent_name, sizeof(object->grandparent_name),
		 "%s-root", name);
	snprintf(object->kset_name, sizeof(object->kset_name), "%s", kset_name);
	strscpy(object->subsystem, "test-subsystem");

	object->kobj.name = object->name;
	object->parent.name = object->parent_name;
	object->grandparent.name = object->grandparent_name;
	object->kset.kobj.name = object->kset_name;
	object->kobj.kset = &object->kset;
	object->kobj.parent = &object->kset.kobj;
	object->kset.uevent_ops = &event_test_ops;
	object->filter_result = 1;
	object->capture_env = true;
}

static void reset_event_object(struct uevent_test_object *object)
{
	atomic_set(&object->obs.callback_count, 0);
	object->obs.count = 0;
	object->obs.order_count = 0;
	object->event_result = 0;
	object->add_modalias = false;
	object->filter_result = 1;
	object->capture_env = true;
	object->kset.uevent_ops = &event_test_ops;
	object->kobj.state_add_uevent_sent = 0;
	object->kobj.state_remove_uevent_sent = 0;
	object->kobj.uevent_suppress = 0;
	object->kobj.kset = &object->kset;
	object->kobj.parent = &object->kset.kobj;
	object->kset.kobj.parent = NULL;
}

static void expect_entries(struct kunit *test,
			   const struct uevent_test_observation *obs,
			   const char *const *expected, int count)
{
	int index;

	KUNIT_EXPECT_EQ(test, count, obs->count);
	for (index = 0; index < count; index++)
		KUNIT_EXPECT_STREQ(test, expected[index], obs->entries[index]);
}

static void record_order(struct uevent_test_observation *obs, int value)
{
	if (obs->order_count < UEVENT_TEST_MAX_ORDER)
		obs->order[obs->order_count++] = value;
}

static int bus_uevent_callback(const struct device *dev,
			       struct kobj_uevent_env *env)
{
	struct device_uevent_test_context *context;
	int ret;

	context = container_of(dev, struct device_uevent_test_context, dev);
	record_order(&context->obs, 1);
	ret = add_uevent_var(env, "BUSKEY=test");
	if (ret)
		return ret;
	return context->bus_result;
}

static int class_uevent_callback(const struct device *dev,
				 struct kobj_uevent_env *env)
{
	struct device_uevent_test_context *context;
	int ret;

	context = container_of(dev, struct device_uevent_test_context, dev);
	record_order(&context->obs, 2);
	ret = add_uevent_var(env, "CLASSKEY=test");
	if (ret)
		return ret;
	return context->class_result;
}

static int type_uevent_callback(const struct device *dev,
				struct kobj_uevent_env *env)
{
	struct device_uevent_test_context *context;
	int ret;

	context = container_of(dev, struct device_uevent_test_context, dev);
	record_order(&context->obs, 3);
	ret = add_uevent_var(env, "TYPEKEY=test");
	if (ret)
		return ret;
	return context->type_result;
}

static char *type_devnode_callback(const struct device *dev, umode_t *mode,
				   kuid_t *uid, kgid_t *gid)
{
	struct device_uevent_test_context *context;

	context = container_of(dev, struct device_uevent_test_context, dev);
	if (!context->type_devnode)
		return NULL;

	*mode = 0600;
	*uid = make_kuid(&init_user_ns, 1234);
	*gid = make_kgid(&init_user_ns, 5678);
	return kstrdup("test-devnode", GFP_KERNEL);
}

static const struct device_type uevent_test_device_type = {
	.name = "uevent-test-type",
	.uevent = type_uevent_callback,
	.devnode = type_devnode_callback,
};

static const struct device_type uevent_test_empty_device_type = {
	.name = "uevent-test-type",
};

static const struct bus_type uevent_test_bus_template = {
	.name = "uevent-test-bus",
	.uevent = bus_uevent_callback,
};

static char *class_devnode_callback(const struct device *dev, umode_t *mode)
{
	struct device_uevent_test_context *context;

	context = container_of(dev, struct device_uevent_test_context, dev);
	if (!context->class_devnode)
		return NULL;

	*mode = 0640;
	return kstrdup("class-devnode", GFP_KERNEL);
}

static void device_uevent_test_release(struct device *dev)
{
}

static int device_context_init(struct kunit *test,
			       struct device_uevent_test_context **out)
{
	struct device_uevent_test_context *context;
	const struct kset_uevent_ops *device_ops;
	int ret;

	context = kunit_kzalloc(test, sizeof(*context), GFP_KERNEL);
	if (!context)
		return -ENOMEM;

	device_initialize(&context->dev);
	context->dev.release = device_uevent_test_release;
	context->bus_data = kunit_kzalloc(
		test, sizeof(uevent_test_bus_template), GFP_KERNEL);
	if (!context->bus_data) {
		put_device(&context->dev);
		return -ENOMEM;
	}
	memcpy(context->bus_data, &uevent_test_bus_template,
	       sizeof(uevent_test_bus_template));
	context->dev.bus = context->bus_data;
	ret = dev_set_name(&context->dev, "uevent-test-device");
	if (ret) {
		put_device(&context->dev);
		return ret;
	}

	snprintf(context->kset_name, sizeof(context->kset_name),
		 "uevent-test-kset");
	context->kset.kobj.name = context->kset_name;
	context->dev.kobj.kset = &context->kset;
	context->dev.kobj.parent = &context->kset.kobj;

	context->class.name = "uevent-test-class";
	context->class.dev_uevent = class_uevent_callback;
	context->class.devnode = class_devnode_callback;
	context->dev.type = &uevent_test_device_type;
	context->dev.class = &context->class;
	context->driver.name = "uevent-test-driver";
	context->dev.driver = &context->driver;
	context->dev.devt = MKDEV(240, 17);

	device_ops = device_uevent_state_test_ops();
	context->kset.uevent_ops = device_ops;

	atomic_set(&context->obs.callback_count, 0);
	context->type_devnode = true;
	*out = context;
	return 0;
}

static int
register_device_context_bus(struct device_uevent_test_context *context)
{
	int ret;

	ret = bus_register(context->bus_data);
	if (ret)
		return ret;
	context->bus_registered = true;
	return 0;
}

static void finish_device_context(struct device_uevent_test_context *context)
{
	put_device(&context->dev);
	if (context->bus_registered) {
		bus_unregister(context->bus_data);
		context->bus_registered = false;
	}
}

static void uevent_state_test_event_assembly(struct kunit *test)
{
	static const char *const expected_initial[] = {
		"ACTION=add",
		"DEVPATH=/test-kset/test-device",
		"SUBSYSTEM=test-subsystem",
		"ONE=1",
		"TWO=2",
	};
	static const char *const expected_wrapper[] = {
		"ACTION=change",
		"DEVPATH=/test-kset/test-device",
		"SUBSYSTEM=test-subsystem",
	};
	static const char *const expected_parent[] = {
		"ACTION=move",
		"DEVPATH=/test-kset/test-root/test-parent/test-device",
		"SUBSYSTEM=test-subsystem",
	};
	struct uevent_test_object *object;
	char caller_one[] = "ONE=1";
	char caller_two[] = "TWO=2";
	char *caller[3];
	int ret;

	caller[0] = caller_one;
	caller[1] = caller_two;
	caller[2] = NULL;
	object = kunit_kzalloc(test, sizeof(*object), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	init_event_object(object, "test-device", "test-kset");

	ret = kobject_uevent_env(&object->kobj, KOBJ_ADD, caller);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&object->obs.callback_count));
	KUNIT_EXPECT_TRUE(test, object->kobj.state_add_uevent_sent);
	expect_entries(test, &object->obs, expected_initial,
		       ARRAY_SIZE(expected_initial));

	atomic_set(&object->obs.callback_count, 0);
	ret = kobject_uevent(&object->kobj, KOBJ_CHANGE);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&object->obs.callback_count));
	expect_entries(test, &object->obs, expected_wrapper,
		       ARRAY_SIZE(expected_wrapper));

	atomic_set(&object->obs.callback_count, 0);
	object->kobj.kset = NULL;
	object->kobj.parent = &object->parent;
	object->parent.name = "test-parent";
	object->parent.kset = NULL;
	object->parent.parent = &object->grandparent;
	object->grandparent.name = "test-root";
	object->grandparent.kset = &object->kset;
	object->grandparent.parent = &object->kset.kobj;
	ret = kobject_uevent(&object->kobj, KOBJ_MOVE);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&object->obs.callback_count));
	expect_entries(test, &object->obs, expected_parent,
		       ARRAY_SIZE(expected_parent));
}

static void uevent_state_test_suppression_and_filter(struct kunit *test)
{
	struct uevent_test_object *object;
	int ret;

	object = kunit_kzalloc(test, sizeof(*object), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	init_event_object(object, "filter-device", "filter-kset");

	object->kobj.uevent_suppress = 1;
	ret = kobject_uevent(&object->kobj, KOBJ_REMOVE);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&object->obs.callback_count));
	KUNIT_EXPECT_TRUE(test, object->kobj.state_remove_uevent_sent);

	reset_event_object(object);
	object->filter_result = 0;
	ret = kobject_uevent(&object->kobj, KOBJ_ADD);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&object->obs.callback_count));
	KUNIT_EXPECT_FALSE(test, object->kobj.state_add_uevent_sent);

	reset_event_object(object);
	object->subsystem[0] = '\0';
	ret = kobject_uevent(&object->kobj, KOBJ_ADD);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&object->obs.callback_count));
	KUNIT_EXPECT_FALSE(test, object->kobj.state_add_uevent_sent);

	reset_event_object(object);
	object->kobj.kset = NULL;
	object->kobj.parent = NULL;
	ret = kobject_uevent(&object->kobj, KOBJ_REMOVE);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	KUNIT_EXPECT_TRUE(test, object->kobj.state_remove_uevent_sent);

	reset_event_object(object);
	object->kobj.kset = NULL;
	object->kobj.parent = NULL;
	ret = kobject_uevent(&object->kobj, KOBJ_ADD);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	KUNIT_EXPECT_FALSE(test, object->kobj.state_add_uevent_sent);
}

static void uevent_state_test_synthetic_parsing(struct kunit *test)
{
	static const char *const expected_no_args[] = {
		"ACTION=change",
		"DEVPATH=/test-kset/synth-device",
		"SUBSYSTEM=test-subsystem",
		"SYNTH_UUID=0",
	};
	static const char *const expected_args[] = {
		"ACTION=add",
		"DEVPATH=/test-kset/synth-device",
		"SUBSYSTEM=test-subsystem",
		"SYNTH_UUID=550e8400-e29b-41d4-a716-446655440000",
		"SYNTH_ARG_FOO=bar",
		"SYNTH_ARG_A1=2",
	};
	static const char uuid[] = "550e8400-e29b-41d4-a716-446655440000";
	struct uevent_test_object *object;
	char buffer[192];
	char nul_action[] = "offline";
	int ret;

	object = kunit_kzalloc(test, sizeof(*object), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	init_event_object(object, "synth-device", "test-kset");

	ret = kobject_synth_uevent(&object->kobj, "change\n", 7);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&object->obs.callback_count));
	expect_entries(test, &object->obs, expected_no_args,
		       ARRAY_SIZE(expected_no_args));

	reset_event_object(object);
	snprintf(buffer, sizeof(buffer), "add %s FOO=bar A1=2\n", uuid);
	ret = kobject_synth_uevent(&object->kobj, buffer, strlen(buffer));
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, object->kobj.state_add_uevent_sent);
	expect_entries(test, &object->obs, expected_args,
		       ARRAY_SIZE(expected_args));

	reset_event_object(object);
	ret = kobject_synth_uevent(&object->kobj, nul_action,
				   sizeof(nul_action));
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&object->obs.callback_count));

	reset_event_object(object);
	ret = kobject_synth_uevent(&object->kobj, "unknown", 7);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&object->obs.callback_count));

	snprintf(buffer, sizeof(buffer), "change not-a-uuid FOO=bar\n");
	ret = kobject_synth_uevent(&object->kobj, buffer, strlen(buffer));
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);

	snprintf(buffer, sizeof(buffer), "change %s FOO=bar%c%c", uuid, ' ',
		 '\n');
	ret = kobject_synth_uevent(&object->kobj, buffer, strlen(buffer));
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);

	snprintf(buffer, sizeof(buffer), "change %s FOO-bar=1\n", uuid);
	ret = kobject_synth_uevent(&object->kobj, buffer, strlen(buffer));
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&object->obs.callback_count));
}

static void uevent_state_test_modalias_removal(struct kunit *test)
{
	struct uevent_test_object *object;
	struct kobj_uevent_env *env;
	int ret;

	env = kunit_kzalloc(test, sizeof(*env), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, env);

	KUNIT_ASSERT_EQ(test, 0, add_uevent_var(env, "FIRST=1"));
	KUNIT_ASSERT_EQ(test, 0, add_uevent_var(env, "MODALIAS=one"));
	KUNIT_ASSERT_EQ(test, 0, add_uevent_var(env, "MIDDLE=2"));
	KUNIT_ASSERT_EQ(test, 0, add_uevent_var(env, "MODALIAS=two"));
	KUNIT_ASSERT_EQ(test, 0, add_uevent_var(env, "LAST=3"));

	device_uevent_state_test_zap_modalias_env(env);
	KUNIT_EXPECT_EQ(test, 3, env->envp_idx);
	KUNIT_EXPECT_STREQ(test, "FIRST=1", env->envp[0]);
	KUNIT_EXPECT_STREQ(test, "MIDDLE=2", env->envp[1]);
	KUNIT_EXPECT_STREQ(test, "LAST=3", env->envp[2]);
	KUNIT_EXPECT_EQ(test,
			strlen("FIRST=1") + strlen("MIDDLE=2") +
				strlen("LAST=3") + 3,
			env->buflen);

	object = kunit_kzalloc(test, sizeof(*object), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	init_event_object(object, "unbind-device", "test-kset");
	object->add_modalias = true;
	object->capture_env = false;
	ret = kobject_uevent(&object->kobj, KOBJ_UNBIND);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&object->obs.callback_count));
}

static void uevent_state_test_device_callbacks(struct kunit *test)
{
	static const char *const expected_direct[] = {
		"MAJOR=240",
		"MINOR=17",
		"DEVNAME=test-devnode",
		"DEVMODE=0600",
		"DEVUID=1234",
		"DEVGID=5678",
		"DEVTYPE=uevent-test-type",
		"DRIVER=uevent-test-driver",
		"BUSKEY=test",
		"CLASSKEY=test",
		"TYPEKEY=test",
	};
	struct device_uevent_test_context *context;
	const struct kset_uevent_ops *ops;
	struct kobj_uevent_env *env;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, device_context_init(test, &context));
	KUNIT_ASSERT_EQ(test, 0, register_device_context_bus(context));
	ops = device_uevent_state_test_ops();
	env = kunit_kzalloc(test, sizeof(*env), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, env);

	KUNIT_EXPECT_EQ(test, 1, ops->filter(&context->dev.kobj));
	KUNIT_EXPECT_STREQ(test, "uevent-test-bus",
			   ops->name(&context->dev.kobj));

	context->dev.bus = NULL;
	KUNIT_EXPECT_EQ(test, 1, ops->filter(&context->dev.kobj));
	KUNIT_EXPECT_STREQ(test, "uevent-test-class",
			   ops->name(&context->dev.kobj));
	context->dev.class = NULL;
	KUNIT_EXPECT_EQ(test, 0, ops->filter(&context->dev.kobj));
	context->dev.bus = context->bus_data;
	context->dev.class = &context->class;

	ret = ops->uevent(&context->dev.kobj, env);
	KUNIT_EXPECT_EQ(test, 0, ret);
	context->obs.count = min_t(int, env->envp_idx, UEVENT_TEST_MAX_ENTRIES);
	for (int index = 0; index < context->obs.count; index++)
		strscpy(context->obs.entries[index], env->envp[index],
			UEVENT_TEST_ENTRY_LEN);
	expect_entries(test, &context->obs, expected_direct,
		       ARRAY_SIZE(expected_direct));
	KUNIT_EXPECT_EQ(test, 3, context->obs.order_count);
	KUNIT_EXPECT_EQ(test, 1, context->obs.order[0]);
	KUNIT_EXPECT_EQ(test, 2, context->obs.order[1]);
	KUNIT_EXPECT_EQ(test, 3, context->obs.order[2]);

	memset(env, 0, sizeof(*env));
	context->obs.count = 0;
	context->obs.order_count = 0;
	context->bus_result = -EIO;
	context->class_result = 0;
	context->type_result = -EINVAL;
	ret = ops->uevent(&context->dev.kobj, env);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	KUNIT_EXPECT_EQ(test, 3, context->obs.order_count);

	context->dev.type = &uevent_test_empty_device_type;
	ret = ops->uevent(&context->dev.kobj, env);
	KUNIT_EXPECT_EQ(test, 0, ret);
	context->dev.type = &uevent_test_device_type;

	finish_device_context(context);
}

static void uevent_state_test_full_device_event(struct kunit *test)
{
	struct device_uevent_test_context *context;
	char caller_value[] = "CALLER=1";
	char *caller[2];
	int ret;

	caller[0] = caller_value;
	caller[1] = NULL;
	KUNIT_ASSERT_EQ(test, 0, device_context_init(test, &context));
	KUNIT_ASSERT_EQ(test, 0, register_device_context_bus(context));

	ret = kobject_uevent_env(&context->dev.kobj, KOBJ_ADD, caller);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, context->dev.kobj.state_add_uevent_sent);
	KUNIT_EXPECT_EQ(test, 3, context->obs.order_count);

	context->dev.kobj.state_add_uevent_sent = 0;
	context->type_result = -EIO;
	context->obs.order_count = 0;
	ret = kobject_uevent_env(&context->dev.kobj, KOBJ_ADD, caller);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_FALSE(test, context->dev.kobj.state_add_uevent_sent);

	context->type_result = 0;
	ret = kobject_uevent_env(&context->dev.kobj, KOBJ_ADD, caller);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, context->dev.kobj.state_add_uevent_sent);

	finish_device_context(context);
}

#ifdef CONFIG_NET
static const struct ns_common *net_test_namespace(const struct kobject *kobj)
{
	return &init_net.ns;
}

static const struct kobj_ns_type_operations *
net_test_child_ops(const struct kobject *kobj)
{
	return &net_ns_type_operations;
}
#endif

static void uevent_state_test_network_selection(struct kunit *test)
{
#ifdef CONFIG_NET
	static const struct kobj_type net_test_ktype = {
		.namespace = net_test_namespace,
	};
	static const struct kobj_type net_test_parent_ktype = {
		.child_ns_type = net_test_child_ops,
	};
#endif
	struct uevent_test_object *object;
	int ret;

	object = kunit_kzalloc(test, sizeof(*object), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	init_event_object(object, "net-device", "net-kset");
	object->kobj.parent = &object->parent;
	object->parent.name = "net-parent";

#ifdef CONFIG_NET
#ifdef CONFIG_RUST_DEVICE_UEVENT_STATE
	rust_device_uevent_state_test_reset();
	rust_device_uevent_state_test_scope(&object->kobj);
	rust_device_uevent_state_test_capture(true);
#endif
	ret = kobject_uevent(&object->kobj, KOBJ_CHANGE);
	KUNIT_EXPECT_EQ(test, 0, ret);
#ifdef CONFIG_RUST_DEVICE_UEVENT_STATE
	KUNIT_EXPECT_EQ(test, 1,
			rust_device_uevent_state_test_count(
				RUST_DEVICE_UEVENT_TEST_NET_BROADCAST));
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_device_uevent_state_test_count(
			RUST_DEVICE_UEVENT_TEST_NET_BROADCAST_UNTAGGED));
	KUNIT_EXPECT_EQ(test, 0,
			rust_device_uevent_state_test_count(
				RUST_DEVICE_UEVENT_TEST_NET_BROADCAST_TAGGED));
#endif

	object->parent.ktype = &net_test_parent_ktype;
	object->kobj.ktype = &net_test_ktype;

#ifdef CONFIG_RUST_DEVICE_UEVENT_STATE
	rust_device_uevent_state_test_reset();
	rust_device_uevent_state_test_scope(&object->kobj);
	rust_device_uevent_state_test_capture(true);
#endif
	ret = kobject_uevent(&object->kobj, KOBJ_CHANGE);
	KUNIT_EXPECT_EQ(test, 0, ret);
#ifdef CONFIG_RUST_DEVICE_UEVENT_STATE
	KUNIT_EXPECT_EQ(test, init_net.uevent_sock ? 1U : 0U,
			rust_device_uevent_state_test_count(
				RUST_DEVICE_UEVENT_TEST_NET_BROADCAST_TAGGED));
	KUNIT_EXPECT_EQ(
		test, init_net.uevent_sock ? 0U : 1U,
		rust_device_uevent_state_test_count(
			RUST_DEVICE_UEVENT_TEST_NET_BROADCAST_UNTAGGED));
	rust_device_uevent_state_test_reset();
#endif
#else
	ret = kobject_uevent(&object->kobj, KOBJ_CHANGE);
	KUNIT_EXPECT_EQ(test, 0, ret);
#endif
}

static int uevent_state_test_worker(void *data)
{
	struct uevent_test_worker *worker = data;
	int index;
	int ret;

	for (index = 0; index < 32; index++) {
		ret = kobject_uevent(&worker->object.kobj, KOBJ_CHANGE);
		if (ret) {
			worker->failed = true;
			break;
		}
	}
	complete(&worker->done);
	return 0;
}

static void uevent_state_test_concurrent(struct kunit *test)
{
	struct uevent_test_worker *workers;
	s64 seqnum;
	int started = 0;
	int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires concurrent CPUs");
		return;
	}

	workers = kunit_kzalloc(test, sizeof(*workers) * 4, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	for (index = 0; index < 4; index++) {
		init_event_object(&workers[index].object, "concurrent-device",
				  "concurrent-kset");
		init_completion(&workers[index].done);
	}

	seqnum = atomic64_read(&uevent_seqnum);
	for (index = 0; index < 4; index++) {
		struct task_struct *task;

		task = kthread_run(uevent_state_test_worker, &workers[index],
				   "uevent-kunit-%d", index);
		if (IS_ERR(task))
			break;
		workers[index].task = task;
		started++;
	}

	for (index = 0; index < started; index++) {
		wait_for_completion(&workers[index].done);
		kthread_stop(workers[index].task);
		KUNIT_EXPECT_FALSE(test, workers[index].failed);
		KUNIT_EXPECT_EQ(
			test, 32,
			atomic_read(&workers[index].object.obs.callback_count));
	}
	KUNIT_EXPECT_EQ(test, 4, started);
	KUNIT_EXPECT_GE(test, atomic64_read(&uevent_seqnum) - seqnum, 128);
}

#ifdef CONFIG_RUST_DEVICE_UEVENT_STATE
static void uevent_state_test_failure_recovery(struct kunit *test)
{
	static const unsigned int event_stages[] = {
		RUST_DEVICE_UEVENT_TEST_ENV_ALLOC,
		RUST_DEVICE_UEVENT_TEST_PATH_ALLOC,
		RUST_DEVICE_UEVENT_TEST_ACTION_VAR,
		RUST_DEVICE_UEVENT_TEST_DEVPATH_VAR,
		RUST_DEVICE_UEVENT_TEST_SUBSYSTEM_VAR,
		RUST_DEVICE_UEVENT_TEST_CALLER_VAR,
		RUST_DEVICE_UEVENT_TEST_KSET_EVENT,
		RUST_DEVICE_UEVENT_TEST_ADD_FLAG,
		RUST_DEVICE_UEVENT_TEST_SEQUENCE,
		RUST_DEVICE_UEVENT_TEST_NET_BROADCAST,
	};
	static const unsigned int synth_stages[] = {
		RUST_DEVICE_UEVENT_TEST_SYNTH_ENV_ALLOC,
		RUST_DEVICE_UEVENT_TEST_SYNTH_UUID_VAR,
		RUST_DEVICE_UEVENT_TEST_SYNTH_ARG_VAR,
		RUST_DEVICE_UEVENT_TEST_SYNTH_DISPATCH,
	};
	static const char uuid[] = "550e8400-e29b-41d4-a716-446655440000";
	struct uevent_test_object *object;
	char caller_value[] = "FAIL=1";
	char *caller[2];
	char buffer[192];
	unsigned int callback_count;
	unsigned int add_sent;
	int ret;
	int index;

	caller[0] = caller_value;
	caller[1] = NULL;
	object = kunit_kzalloc(test, sizeof(*object), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	init_event_object(object, "failure-device", "failure-kset");

	for (index = 0; index < ARRAY_SIZE(event_stages); index++) {
		unsigned int stage = event_stages[index];

		reset_event_object(object);
		rust_device_uevent_state_test_reset();
		rust_device_uevent_state_test_scope(&object->kobj);
		rust_device_uevent_state_test_capture(true);
		rust_device_uevent_state_test_fail_next(stage);
		ret = kobject_uevent_env(&object->kobj, KOBJ_ADD, caller);

		KUNIT_EXPECT_EQ(test, -EIO, ret);
		KUNIT_EXPECT_EQ(test, 1,
				rust_device_uevent_state_test_failure_count());
		callback_count = stage >= RUST_DEVICE_UEVENT_TEST_ADD_FLAG ? 1 :
									     0;
		KUNIT_EXPECT_EQ(test, callback_count,
				atomic_read(&object->obs.callback_count));
		add_sent = object->kobj.state_add_uevent_sent;
		KUNIT_EXPECT_EQ(
			test, add_sent,
			(unsigned int)(stage >=
				       RUST_DEVICE_UEVENT_TEST_SEQUENCE));
		KUNIT_EXPECT_EQ(test,
				stage >= RUST_DEVICE_UEVENT_TEST_SEQUENCE ? 1U :
									    0U,
				rust_device_uevent_state_test_count(
					RUST_DEVICE_UEVENT_TEST_SEQUENCE));

		rust_device_uevent_state_test_reset();
		reset_event_object(object);
		ret = kobject_uevent_env(&object->kobj, KOBJ_ADD, caller);
		KUNIT_EXPECT_EQ(test, 0, ret);
	}

	reset_event_object(object);
	rust_device_uevent_state_test_reset();
	rust_device_uevent_state_test_scope(&object->kobj);
	rust_device_uevent_state_test_capture(true);
	rust_device_uevent_state_test_fail_next(
		RUST_DEVICE_UEVENT_TEST_UNBIND_ZAP);
	ret = kobject_uevent(&object->kobj, KOBJ_UNBIND);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_EQ(test, 0,
			rust_device_uevent_state_test_count(
				RUST_DEVICE_UEVENT_TEST_SEQUENCE));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&object->obs.callback_count));

	rust_device_uevent_state_test_reset();
	ret = kobject_uevent(&object->kobj, KOBJ_UNBIND);
	KUNIT_EXPECT_EQ(test, 0, ret);

	snprintf(buffer, sizeof(buffer), "add %s FOO=bar\n", uuid);
	for (index = 0; index < ARRAY_SIZE(synth_stages); index++) {
		unsigned int stage = synth_stages[index];

		reset_event_object(object);
		rust_device_uevent_state_test_reset();
		rust_device_uevent_state_test_scope(&object->kobj);
		rust_device_uevent_state_test_capture(true);
		rust_device_uevent_state_test_fail_next(stage);
		ret = kobject_synth_uevent(&object->kobj, buffer,
					   strlen(buffer));
		KUNIT_EXPECT_EQ(test, -EIO, ret);
		KUNIT_EXPECT_EQ(test, 0,
				atomic_read(&object->obs.callback_count));
		KUNIT_EXPECT_EQ(test, 0,
				rust_device_uevent_state_test_count(
					RUST_DEVICE_UEVENT_TEST_SEQUENCE));

		rust_device_uevent_state_test_reset();
		reset_event_object(object);
		ret = kobject_synth_uevent(&object->kobj, buffer,
					   strlen(buffer));
		KUNIT_EXPECT_EQ(test, 0, ret);
	}
	rust_device_uevent_state_test_reset();
}

static void uevent_state_test_trace(struct kunit *test)
{
	static const unsigned int expected_normal[] = {
		RUST_DEVICE_UEVENT_TEST_ENV_ALLOC,
		RUST_DEVICE_UEVENT_TEST_PATH_ALLOC,
		RUST_DEVICE_UEVENT_TEST_ACTION_VAR,
		RUST_DEVICE_UEVENT_TEST_DEVPATH_VAR,
		RUST_DEVICE_UEVENT_TEST_SUBSYSTEM_VAR,
		RUST_DEVICE_UEVENT_TEST_CALLER_VAR,
		RUST_DEVICE_UEVENT_TEST_KSET_EVENT,
		RUST_DEVICE_UEVENT_TEST_ADD_FLAG,
		RUST_DEVICE_UEVENT_TEST_SEQUENCE,
		RUST_DEVICE_UEVENT_TEST_NET_BROADCAST,
		RUST_DEVICE_UEVENT_TEST_NET_BROADCAST_UNTAGGED,
	};
	static const unsigned int expected_synth[] = {
		RUST_DEVICE_UEVENT_TEST_SYNTH_ENV_ALLOC,
		RUST_DEVICE_UEVENT_TEST_SYNTH_UUID_VAR,
		RUST_DEVICE_UEVENT_TEST_SYNTH_ARG_VAR,
		RUST_DEVICE_UEVENT_TEST_SYNTH_DISPATCH,
		RUST_DEVICE_UEVENT_TEST_ENV_ALLOC,
		RUST_DEVICE_UEVENT_TEST_PATH_ALLOC,
		RUST_DEVICE_UEVENT_TEST_ACTION_VAR,
		RUST_DEVICE_UEVENT_TEST_DEVPATH_VAR,
		RUST_DEVICE_UEVENT_TEST_SUBSYSTEM_VAR,
		RUST_DEVICE_UEVENT_TEST_CALLER_VAR,
		RUST_DEVICE_UEVENT_TEST_KSET_EVENT,
		RUST_DEVICE_UEVENT_TEST_ADD_FLAG,
		RUST_DEVICE_UEVENT_TEST_SEQUENCE,
		RUST_DEVICE_UEVENT_TEST_NET_BROADCAST,
		RUST_DEVICE_UEVENT_TEST_NET_BROADCAST_UNTAGGED,
	};
	static const char uuid[] = "550e8400-e29b-41d4-a716-446655440000";
	struct uevent_test_object *object;
	char caller_value[] = "TRACE=1";
	char *caller[2];
	char buffer[192];
	int ret;
	int index;

	caller[0] = caller_value;
	caller[1] = NULL;
	object = kunit_kzalloc(test, sizeof(*object), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	init_event_object(object, "trace-device", "trace-kset");

	rust_device_uevent_state_test_reset();
	rust_device_uevent_state_test_scope(&object->kobj);
	rust_device_uevent_state_test_capture(true);
	ret = kobject_uevent_env(&object->kobj, KOBJ_ADD, caller);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(expected_normal),
			rust_device_uevent_state_test_trace_count());
	for (index = 0; index < ARRAY_SIZE(expected_normal); index++)
		KUNIT_EXPECT_EQ(test, expected_normal[index],
				rust_device_uevent_state_test_trace_at(index));

	reset_event_object(object);
	snprintf(buffer, sizeof(buffer), "add %s TRACE=2\n", uuid);
	rust_device_uevent_state_test_reset();
	rust_device_uevent_state_test_scope(&object->kobj);
	rust_device_uevent_state_test_capture(true);
	ret = kobject_synth_uevent(&object->kobj, buffer, strlen(buffer));
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(expected_synth),
			rust_device_uevent_state_test_trace_count());
	for (index = 0; index < ARRAY_SIZE(expected_synth); index++)
		KUNIT_EXPECT_EQ(test, expected_synth[index],
				rust_device_uevent_state_test_trace_at(index));
	rust_device_uevent_state_test_reset();
}
#endif

static struct kunit_case device_uevent_state_test_cases[] = {
	KUNIT_CASE(uevent_state_test_event_assembly),
	KUNIT_CASE(uevent_state_test_suppression_and_filter),
	KUNIT_CASE(uevent_state_test_synthetic_parsing),
	KUNIT_CASE(uevent_state_test_modalias_removal),
	KUNIT_CASE(uevent_state_test_device_callbacks),
	KUNIT_CASE(uevent_state_test_full_device_event),
	KUNIT_CASE(uevent_state_test_network_selection),
	KUNIT_CASE(uevent_state_test_concurrent),
#ifdef CONFIG_RUST_DEVICE_UEVENT_STATE
	KUNIT_CASE(uevent_state_test_failure_recovery),
	KUNIT_CASE(uevent_state_test_trace),
#endif
	{}
};

static struct kunit_suite device_uevent_state_test_suite = {
	.name = "device_uevent_state",
	.test_cases = device_uevent_state_test_cases,
};

kunit_test_suite(device_uevent_state_test_suite);
