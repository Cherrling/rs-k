// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/atomic.h>
#include <linux/container_of.h>
#include <linux/device-attribute-group-state-rust.h>
#include <linux/errno.h>
#include <linux/fwnode.h>
#include <linux/fs.h>
#include <linux/jiffies.h>
#include <linux/kobject.h>
#include <linux/kthread.h>
#include <linux/mount.h>
#include <linux/namei.h>
#include <linux/path.h>
#include <linux/sched.h>
#include <linux/smp.h>
#include <linux/string.h>
#include <linux/sysfs.h>
#include <uapi/linux/mount.h>

#include "../../fs/internal.h"

#define GROUP_TEST_WORKERS 4
#define GROUP_TEST_ITERATIONS 64
#define GROUP_TEST_TIMEOUT_MS 30000
#define GROUP_TEST_ATTRS 8
#define GROUP_TEST_ORDER 8
#define GROUP_TEST_LIST 6

static const struct device_type group_test_device_type = {
	.name = "device-attr-type",
};

struct group_test_object {
	struct kobject kobj;
	struct attribute attrs[GROUP_TEST_ATTRS];
	struct attribute worker_attrs[GROUP_TEST_WORKERS];
	struct attribute merge_attrs[3];
	const struct bin_attribute *bin_attrs;
	struct attribute *attr_lists[3][GROUP_TEST_LIST];
	const struct bin_attribute *bin_list[3];
	struct attribute_group groups[3];
	struct attribute_group named_group;
	struct attribute_group merge_group;
	struct attribute_group worker_groups[GROUP_TEST_WORKERS];
	int visible_modes[GROUP_TEST_ATTRS];
	umode_t bin_modes[2];
	size_t bin_sizes[2];
	atomic_t visible_calls;
	atomic_t const_visible_calls;
	atomic_t bin_visible_calls;
	atomic_t bin_size_calls;
	atomic_t releases;
};

struct group_test_device {
	__typeof_unqual__(group_test_device_type) type;
	struct device dev;
	struct class class;
	struct fwnode_handle fwnode;
	struct attribute class_attr;
	struct attribute type_attr;
	struct attribute dev_attr;
	struct attribute removable_blocker;
	struct attribute managed_attr;
	struct attribute *class_attrs[2];
	struct attribute *type_attrs[2];
	struct attribute *dev_attrs[2];
	struct attribute *removable_attrs[2];
	struct attribute *managed_attrs[2];
	struct attribute_group class_group;
	struct attribute_group type_group;
	struct attribute_group dev_group;
	struct attribute_group removable_group;
	struct attribute_group managed_group;
	const struct attribute_group *class_groups[2];
	const struct attribute_group *type_groups[2];
	const struct attribute_group *dev_groups[2];
	int order[GROUP_TEST_ORDER];
	int order_count;
	atomic_t group_calls;
	atomic_t releases;
};

struct group_test_worker {
	struct kobject *kobj;
	struct attribute_group *group;
	atomic_t *ready;
	atomic_t *start;
	atomic_t *done;
	atomic_t *errors;
};

static bool group_test_sysfs_mounted;
static struct path group_test_sysfs_root;

#ifdef CONFIG_DEBUG_LOCK_ALLOC
static struct lock_class_key group_test_bin_attr_keys[2];
#endif

static const struct bin_attribute group_test_bin_attrs[2] = {
	[0] = {
		.attr = {
			.name = "binary-a",
			.mode = 0644,
#ifdef CONFIG_DEBUG_LOCK_ALLOC
			.key = &group_test_bin_attr_keys[0],
#endif
		},
		.size = 8,
	},
	[1] = {
		.attr = {
			.name = "binary-b",
			.mode = 0644,
#ifdef CONFIG_DEBUG_LOCK_ALLOC
			.key = &group_test_bin_attr_keys[1],
#endif
		},
		.size = 8,
	},
};

static int group_test_mkdir(const char *path)
{
	struct filename *name;
	int ret;

	name = getname_kernel(path);
	if (IS_ERR(name))
		return PTR_ERR(name);
	ret = filename_mkdirat(AT_FDCWD, name, 0755);
	putname(name);
	return ret;
}

static int group_test_rmdir(const char *path)
{
	struct filename *name;
	int ret;

	name = getname_kernel(path);
	if (IS_ERR(name))
		return PTR_ERR(name);
	ret = filename_rmdir(AT_FDCWD, name);
	putname(name);
	return ret;
}

static int group_test_suite_init(struct kunit_suite *suite)
{
	struct path mountpoint;
	int ret;

	ret = group_test_mkdir("/sys");
	if (ret && ret != -EEXIST)
		return ret;
	ret = kern_path("/sys", LOOKUP_FOLLOW, &mountpoint);
	if (ret)
		goto out_rmdir;
	ret = path_mount("sysfs", &mountpoint, "sysfs", 0, NULL);
	path_put(&mountpoint);
	if (ret)
		goto out_rmdir;

	group_test_sysfs_mounted = true;
	ret = kern_path("/sys", LOOKUP_FOLLOW | LOOKUP_DIRECTORY,
			&group_test_sysfs_root);
	if (ret) {
		if (!kern_path("/sys", LOOKUP_MOUNTPOINT, &mountpoint))
			path_umount(&mountpoint, MNT_DETACH);
		group_test_sysfs_mounted = false;
		goto out_rmdir;
	}
	return 0;

out_rmdir:
	group_test_rmdir("/sys");
	return ret;
}

static void group_test_suite_exit(struct kunit_suite *suite)
{
	if (group_test_sysfs_mounted) {
		path_umount(&group_test_sysfs_root, MNT_DETACH);
		group_test_sysfs_mounted = false;
	}
	group_test_rmdir("/sys");
}

static struct group_test_object *group_test_object(struct kobject *kobj)
{
	return container_of(kobj, struct group_test_object, kobj);
}

static ssize_t group_test_show(struct kobject *kobj, struct attribute *attr,
			       char *buf)
{
	return sysfs_emit(buf, "group-test\n");
}

static ssize_t group_test_store(struct kobject *kobj, struct attribute *attr,
				const char *buf, size_t count)
{
	return count;
}

static void group_test_release(struct kobject *kobj)
{
	struct group_test_object *object = group_test_object(kobj);

	atomic_inc(&object->releases);
}

static const struct sysfs_ops group_test_ops = {
	.show = group_test_show,
	.store = group_test_store,
};

static const struct kobj_type group_test_ktype = {
	.release = group_test_release,
	.sysfs_ops = &group_test_ops,
};

static umode_t group_test_visible(struct kobject *kobj, struct attribute *attr,
				  int index)
{
	struct group_test_object *object = group_test_object(kobj);

	atomic_inc(&object->visible_calls);
	if (index < 0 || index >= GROUP_TEST_ATTRS)
		return attr->mode;
	return object->visible_modes[index];
}

static umode_t group_test_const_visible(struct kobject *kobj,
					const struct attribute *attr, int index)
{
	struct group_test_object *object = group_test_object(kobj);

	atomic_inc(&object->const_visible_calls);
	if (index < 0 || index >= GROUP_TEST_ATTRS)
		return attr->mode;
	return object->visible_modes[index];
}

static umode_t group_test_bin_visible(struct kobject *kobj,
				      const struct bin_attribute *attr,
				      int index)
{
	struct group_test_object *object = group_test_object(kobj);

	atomic_inc(&object->bin_visible_calls);
	if (index < 0 || index >= 2)
		return attr->attr.mode;
	return object->bin_modes[index];
}

static size_t group_test_bin_size(struct kobject *kobj,
				  const struct bin_attribute *attr, int index)
{
	struct group_test_object *object = group_test_object(kobj);

	atomic_inc(&object->bin_size_calls);
	if (index < 0 || index >= 2)
		return attr->size;
	return object->bin_sizes[index];
}

static void group_test_init_attribute(struct attribute *attr, const char *name,
				      umode_t mode)
{
	memset(attr, 0, sizeof(*attr));
	attr->name = name;
	attr->mode = mode;
	sysfs_attr_init(attr);
}

static void group_test_cleanup(void *data)
{
	struct group_test_object *object = data;

	if (object->kobj.state_in_sysfs)
		kobject_del(&object->kobj);
	kobject_put(&object->kobj);
}

static struct group_test_object *group_test_create_object(struct kunit *test,
							  const char *name)
{
	struct group_test_object *object;
	int ret;

	object = kunit_kzalloc(test, sizeof(*object), GFP_KERNEL);
	if (!object)
		return NULL;
	object->bin_attrs = group_test_bin_attrs;
	kobject_init(&object->kobj, &group_test_ktype);
	ret = kobject_add(&object->kobj, kernel_kobj, "device-attr-group-%s",
			  name);
	if (ret) {
		kobject_put(&object->kobj);
		return NULL;
	}
	if (kunit_add_action_or_reset(test, group_test_cleanup, object)) {
		kobject_del(&object->kobj);
		kobject_put(&object->kobj);
		return NULL;
	}
	return object;
}

static bool group_test_node_exists(struct kobject *kobj, const char *name)
{
	struct kernfs_node *kn;

	kn = kernfs_find_and_get(kobj->sd, name);
	if (!kn)
		return false;
	kernfs_put(kn);
	return true;
}

static bool group_test_node_info(struct kobject *kobj, const char *name,
				 umode_t *mode, loff_t *size)
{
	struct kernfs_node *kn;

	kn = kernfs_find_and_get(kobj->sd, name);
	if (!kn)
		return false;
	if (mode)
		*mode = kn->mode & ~S_IFMT;
	if (size)
		*size = kn->attr.size;
	kernfs_put(kn);
	return true;
}

static bool group_test_group_attr_info(struct kobject *kobj,
				       const char *group_name,
				       const char *attr_name, umode_t *mode,
				       loff_t *size)
{
	struct kernfs_node *group;
	struct kernfs_node *attr;
	bool found = false;

	group = kernfs_find_and_get(kobj->sd, group_name);
	if (!group)
		return false;
	attr = kernfs_find_and_get(group, attr_name);
	if (attr) {
		if (mode)
			*mode = attr->mode & ~S_IFMT;
		if (size)
			*size = attr->attr.size;
		found = true;
		kernfs_put(attr);
	}
	kernfs_put(group);
	return found;
}

static int group_test_online(struct device *dev)
{
	return 0;
}

static int group_test_offline(struct device *dev)
{
	return 0;
}

static const struct bus_type group_test_bus_type = {
	.name = "device-attr-bus",
	.online = group_test_online,
	.offline = group_test_offline,
};

static void group_test_device_release(struct device *dev)
{
	struct group_test_device *context =
		container_of(dev, struct group_test_device, dev);

	atomic_inc(&context->releases);
}

static umode_t group_test_device_visible(struct kobject *kobj,
					 struct attribute *attr, int index)
{
	struct device *dev = kobj_to_dev(kobj);
	struct group_test_device *context =
		container_of(dev, struct group_test_device, dev);
	int order = 0;

	atomic_inc(&context->group_calls);
	if (!strcmp(attr->name, "class-attr"))
		order = 1;
	else if (!strcmp(attr->name, "type-attr"))
		order = 2;
	else if (!strcmp(attr->name, "dev-attr"))
		order = 3;
	if (order && context->order_count < GROUP_TEST_ORDER)
		context->order[context->order_count++] = order;
	return attr->mode;
}

static void group_test_device_cleanup(void *data)
{
	struct group_test_device *context = data;

	device_remove_attrs(&context->dev);
	if (context->dev.kobj.state_in_sysfs)
		kobject_del(&context->dev.kobj);
	kobject_put(&context->dev.kobj);
}

static struct group_test_device *group_test_create_device(struct kunit *test,
							  const char *name)
{
	struct group_test_device *context;
	int ret;

	context = kunit_kzalloc(test, sizeof(*context), GFP_KERNEL);
	if (!context)
		return NULL;

	context->class.name = "device-attr-class";
	context->type = group_test_device_type;

	group_test_init_attribute(&context->class_attr, "class-attr", 0644);
	group_test_init_attribute(&context->type_attr, "type-attr", 0644);
	group_test_init_attribute(&context->dev_attr, "dev-attr", 0644);
	group_test_init_attribute(&context->removable_blocker, "removable",
				  0644);
	group_test_init_attribute(&context->managed_attr, "managed-attr", 0644);
	context->class_attrs[0] = &context->class_attr;
	context->type_attrs[0] = &context->type_attr;
	context->dev_attrs[0] = &context->dev_attr;
	context->removable_attrs[0] = &context->removable_blocker;
	context->managed_attrs[0] = &context->managed_attr;
	context->class_group.attrs = context->class_attrs;
	context->type_group.attrs = context->type_attrs;
	context->dev_group.attrs = context->dev_attrs;
	context->class_group.is_visible = group_test_device_visible;
	context->type_group.is_visible = group_test_device_visible;
	context->dev_group.is_visible = group_test_device_visible;
	context->removable_group.name = "removable-blocker";
	context->removable_group.attrs = context->removable_attrs;
	context->managed_group.name = "managed";
	context->managed_group.attrs = context->managed_attrs;
	context->class_groups[0] = &context->class_group;
	context->type_groups[0] = &context->type_group;
	context->dev_groups[0] = &context->dev_group;
	context->class.dev_groups = context->class_groups;
	context->type.groups = context->type_groups;

	device_initialize(&context->dev);
	context->dev.release = group_test_device_release;
	context->dev.class = &context->class;
	context->dev.type = &context->type;
	context->dev.bus = &group_test_bus_type;
	context->dev.groups = context->dev_groups;
	context->dev.fwnode = &context->fwnode;
	context->dev.removable = DEVICE_FIXED;

	ret = kobject_add(&context->dev.kobj, kernel_kobj,
			  "device-attr-state-%s", name);
	if (ret) {
		kobject_put(&context->dev.kobj);
		return NULL;
	}
	if (kunit_add_action_or_reset(test, group_test_device_cleanup,
				      context)) {
		kobject_del(&context->dev.kobj);
		kobject_put(&context->dev.kobj);
		return NULL;
	}
	return context;
}

static void group_test_creation_removal(struct kunit *test)
{
	struct group_test_object *object;
	umode_t mode;

	object = group_test_create_object(test, "creation");
	KUNIT_ASSERT_NOT_NULL(test, object);

	group_test_init_attribute(&object->attrs[0], "basic-a", 0644);
	group_test_init_attribute(&object->attrs[1], "basic-b", 0600);
	object->attr_lists[0][0] = &object->attrs[0];
	object->attr_lists[0][1] = &object->attrs[1];
	object->groups[0].attrs = object->attr_lists[0];

	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_group(&object->kobj, &object->groups[0]));
	KUNIT_EXPECT_TRUE(test,
			  group_test_node_exists(&object->kobj, "basic-a"));
	KUNIT_EXPECT_TRUE(test,
			  group_test_node_exists(&object->kobj, "basic-b"));
	KUNIT_EXPECT_TRUE(test, group_test_node_info(&object->kobj, "basic-b",
						     &mode, NULL));
	KUNIT_EXPECT_EQ(test, 0600, mode);
	KUNIT_EXPECT_EQ(test, -EEXIST,
			sysfs_create_group(&object->kobj, &object->groups[0]));

	sysfs_remove_group(&object->kobj, &object->groups[0]);
	KUNIT_EXPECT_FALSE(test,
			   group_test_node_exists(&object->kobj, "basic-a"));
	KUNIT_EXPECT_FALSE(test,
			   group_test_node_exists(&object->kobj, "basic-b"));

	group_test_init_attribute(&object->attrs[2], "named-a", 0644);
	object->attr_lists[1][0] = &object->attrs[2];
	object->named_group.name = "creation-dir";
	object->named_group.attrs = object->attr_lists[1];
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_group(&object->kobj,
					   &object->named_group));
	KUNIT_EXPECT_TRUE(test, group_test_node_exists(&object->kobj,
						       "creation-dir"));
	KUNIT_EXPECT_TRUE(
		test, group_test_group_attr_info(&object->kobj, "creation-dir",
						 "named-a", &mode, NULL));
	KUNIT_EXPECT_EQ(test, 0644, mode);

	sysfs_remove_groups(&object->kobj,
			    (const struct attribute_group *const[]){
				    &object->named_group, NULL });
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&object->kobj,
							"creation-dir"));
}

static void group_test_visibility_binary_update(struct kunit *test)
{
	struct group_test_object *object;
	const struct attribute_group *batch[2];
	umode_t mode;
	loff_t size;

	object = group_test_create_object(test, "visibility");
	KUNIT_ASSERT_NOT_NULL(test, object);

	group_test_init_attribute(&object->attrs[0], "visible-a", 0644);
	group_test_init_attribute(&object->attrs[1], "visible-b", 0644);
	object->attr_lists[0][0] = &object->attrs[0];
	object->attr_lists[0][1] = &object->attrs[1];
	object->visible_modes[0] = SYSFS_GROUP_INVISIBLE;
	object->visible_modes[1] = 0644;
	object->named_group.name = "visibility-dir";
	object->named_group.attrs = object->attr_lists[0];
	object->named_group.is_visible = group_test_visible;
	batch[0] = &object->named_group;
	batch[1] = NULL;

	atomic_set(&object->visible_calls, 0);
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_group(&object->kobj,
					   &object->named_group));
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&object->kobj,
							"visibility-dir"));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&object->visible_calls));

	object->visible_modes[0] = 0644;
	object->visible_modes[1] = 0;
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_update_group(&object->kobj,
					   &object->named_group));
	KUNIT_EXPECT_TRUE(test, group_test_node_exists(&object->kobj,
						       "visibility-dir"));
	KUNIT_EXPECT_TRUE(test, group_test_group_attr_info(
					&object->kobj, "visibility-dir",
					"visible-a", &mode, NULL));
	KUNIT_EXPECT_EQ(test, 0644, mode);
	KUNIT_EXPECT_FALSE(test, group_test_group_attr_info(
					 &object->kobj, "visibility-dir",
					 "visible-b", &mode, NULL));

	object->visible_modes[0] = 0444;
	object->visible_modes[1] = 0600;
	KUNIT_ASSERT_EQ(test, 0, sysfs_update_groups(&object->kobj, batch));
	KUNIT_EXPECT_TRUE(test, group_test_group_attr_info(
					&object->kobj, "visibility-dir",
					"visible-a", &mode, NULL));
	KUNIT_EXPECT_EQ(test, 0444, mode);
	KUNIT_EXPECT_TRUE(test, group_test_group_attr_info(
					&object->kobj, "visibility-dir",
					"visible-b", &mode, NULL));
	KUNIT_EXPECT_EQ(test, 0600, mode);

	object->visible_modes[0] = SYSFS_GROUP_INVISIBLE;
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_update_group(&object->kobj,
					   &object->named_group));
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&object->kobj,
							"visibility-dir"));

	object->visible_modes[0] = 0644;
	object->visible_modes[1] = 0;
	object->groups[1].attrs = object->attr_lists[0];
	object->groups[1].is_visible_const = group_test_const_visible;
	atomic_set(&object->const_visible_calls, 0);
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_group(&object->kobj, &object->groups[1]));
	KUNIT_EXPECT_TRUE(test,
			  group_test_node_exists(&object->kobj, "visible-a"));
	KUNIT_EXPECT_FALSE(test,
			   group_test_node_exists(&object->kobj, "visible-b"));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&object->const_visible_calls));
	sysfs_remove_group(&object->kobj, &object->groups[1]);

	object->bin_list[0] = &object->bin_attrs[0];
	object->bin_list[1] = &object->bin_attrs[1];
	object->bin_modes[0] = 0600;
	object->bin_modes[1] = 0;
	object->bin_sizes[0] = 17;
	object->bin_sizes[1] = 23;
	object->groups[2].bin_attrs = object->bin_list;
	object->groups[2].is_bin_visible = group_test_bin_visible;
	object->groups[2].bin_size = group_test_bin_size;
	atomic_set(&object->bin_visible_calls, 0);
	atomic_set(&object->bin_size_calls, 0);

	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_group(&object->kobj, &object->groups[2]));
	KUNIT_EXPECT_TRUE(test, group_test_node_info(&object->kobj, "binary-a",
						     &mode, &size));
	KUNIT_EXPECT_EQ(test, 0600, mode);
	KUNIT_EXPECT_EQ(test, 17, (loff_t)size);
	KUNIT_EXPECT_FALSE(test,
			   group_test_node_exists(&object->kobj, "binary-b"));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&object->bin_visible_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&object->bin_size_calls));
	sysfs_remove_group(&object->kobj, &object->groups[2]);
}

static void group_test_batch_and_merge_rollback(struct kunit *test)
{
	const struct attribute_group *batch[3];
	struct group_test_object *object;

	object = group_test_create_object(test, "rollback");
	KUNIT_ASSERT_NOT_NULL(test, object);

	group_test_init_attribute(&object->attrs[0], "batch-a", 0644);
	group_test_init_attribute(&object->attrs[1], "batch-b", 0644);
	object->attr_lists[0][0] = &object->attrs[0];
	object->attr_lists[1][0] = &object->attrs[1];
	object->groups[0].attrs = object->attr_lists[0];
	object->groups[1].attrs = object->attr_lists[1];
	batch[0] = &object->groups[0];
	batch[1] = &object->groups[1];
	batch[2] = NULL;

	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_file(&object->kobj, &object->attrs[1]));
	KUNIT_EXPECT_EQ(test, -EEXIST,
			sysfs_create_groups(&object->kobj, batch));
	KUNIT_EXPECT_FALSE(test,
			   group_test_node_exists(&object->kobj, "batch-a"));
	KUNIT_EXPECT_FALSE(test,
			   group_test_node_exists(&object->kobj, "batch-b"));

	group_test_init_attribute(&object->attrs[2], "merge-a", 0644);
	group_test_init_attribute(&object->attrs[3], "merge-b", 0644);
	object->attr_lists[2][0] = &object->attrs[2];
	object->named_group.name = "merge-dir";
	object->named_group.attrs = object->attr_lists[2];
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_group(&object->kobj,
					   &object->named_group));

	group_test_init_attribute(&object->merge_attrs[0], "merged-a", 0644);
	group_test_init_attribute(&object->merge_attrs[1], "merged-b", 0644);
	object->attr_lists[1][0] = &object->merge_attrs[0];
	object->attr_lists[1][1] = &object->merge_attrs[1];
	object->merge_group.name = "merge-dir";
	object->merge_group.attrs = object->attr_lists[1];
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_merge_group(&object->kobj, &object->merge_group));
	KUNIT_EXPECT_TRUE(test,
			  group_test_group_attr_info(&object->kobj, "merge-dir",
						     "merged-a", NULL, NULL));
	KUNIT_EXPECT_TRUE(test,
			  group_test_group_attr_info(&object->kobj, "merge-dir",
						     "merged-b", NULL, NULL));
	sysfs_unmerge_group(&object->kobj, &object->merge_group);
	KUNIT_EXPECT_FALSE(
		test, group_test_group_attr_info(&object->kobj, "merge-dir",
						 "merged-a", NULL, NULL));
	KUNIT_EXPECT_FALSE(
		test, group_test_group_attr_info(&object->kobj, "merge-dir",
						 "merged-b", NULL, NULL));

	group_test_init_attribute(&object->merge_attrs[2], "merged-c", 0644);
	object->attr_lists[1][2] = &object->merge_attrs[2];
	object->merge_group.attrs = object->attr_lists[1];
	object->merge_group.name = "missing-dir";
	KUNIT_EXPECT_EQ(test, -ENOENT,
			sysfs_merge_group(&object->kobj, &object->merge_group));

	sysfs_remove_group(&object->kobj, &object->named_group);
}

static void group_test_device_lifecycle(struct kunit *test)
{
	struct group_test_device *context;
	umode_t mode;

	context = group_test_create_device(test, "lifecycle");
	KUNIT_ASSERT_NOT_NULL(test, context);
	atomic_set(&context->group_calls, 0);
	context->order_count = 0;

	KUNIT_ASSERT_EQ(test, 0, device_add_attrs(&context->dev));
	KUNIT_EXPECT_TRUE(test, group_test_node_exists(&context->dev.kobj,
						       "class-attr"));
	KUNIT_EXPECT_TRUE(test, group_test_node_exists(&context->dev.kobj,
						       "type-attr"));
	KUNIT_EXPECT_TRUE(test, group_test_node_exists(&context->dev.kobj,
						       "dev-attr"));
	KUNIT_EXPECT_TRUE(test,
			  group_test_node_exists(&context->dev.kobj, "online"));
	KUNIT_EXPECT_TRUE(test, group_test_node_exists(&context->dev.kobj,
						       "waiting_for_supplier"));
	KUNIT_EXPECT_TRUE(test, group_test_node_info(&context->dev.kobj,
						     "removable", &mode, NULL));
	KUNIT_EXPECT_EQ(test, 0444, mode);
	KUNIT_EXPECT_EQ(test, 3, atomic_read(&context->group_calls));
	KUNIT_EXPECT_EQ(test, 3, context->order_count);
	KUNIT_EXPECT_EQ(test, 1, context->order[0]);
	KUNIT_EXPECT_EQ(test, 2, context->order[1]);
	KUNIT_EXPECT_EQ(test, 3, context->order[2]);

	device_remove_attrs(&context->dev);
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&context->dev.kobj,
							"class-attr"));
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&context->dev.kobj,
							"type-attr"));
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&context->dev.kobj,
							"dev-attr"));
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&context->dev.kobj,
							"online"));
	KUNIT_EXPECT_FALSE(test,
			   group_test_node_exists(&context->dev.kobj,
						  "waiting_for_supplier"));
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&context->dev.kobj,
							"removable"));
}

static void group_test_device_rollback(struct kunit *test)
{
	struct group_test_device *context;

	context = group_test_create_device(test, "device-rollback");
	KUNIT_ASSERT_NOT_NULL(test, context);

	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_file(&context->dev.kobj,
					  &context->removable_blocker));
	KUNIT_EXPECT_EQ(test, -EEXIST, device_add_attrs(&context->dev));
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&context->dev.kobj,
							"class-attr"));
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&context->dev.kobj,
							"type-attr"));
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&context->dev.kobj,
							"dev-attr"));
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&context->dev.kobj,
							"online"));
	KUNIT_EXPECT_FALSE(test,
			   group_test_node_exists(&context->dev.kobj,
						  "waiting_for_supplier"));
	KUNIT_EXPECT_TRUE(test, group_test_node_exists(&context->dev.kobj,
						       "removable"));

	sysfs_remove_file(&context->dev.kobj, &context->removable_blocker);
	KUNIT_ASSERT_EQ(test, 0, device_add_attrs(&context->dev));
	device_remove_attrs(&context->dev);
}

static void group_test_managed_group_lifecycle(struct kunit *test)
{
	struct group_test_device *context;

	context = group_test_create_device(test, "managed");
	KUNIT_ASSERT_NOT_NULL(test, context);

	KUNIT_ASSERT_EQ(test, 0,
			devm_device_add_group(&context->dev,
					      &context->managed_group));
	KUNIT_EXPECT_TRUE(
		test, group_test_group_attr_info(&context->dev.kobj, "managed",
						 "managed-attr", NULL, NULL));
	KUNIT_EXPECT_EQ(test, 1,
			device_attribute_group_state_test_release_devres(
				&context->dev));
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&context->dev.kobj,
							"managed"));
}

static void group_test_edge_conditions(struct kunit *test)
{
	const struct attribute_group *empty_groups[] = {
		&(struct attribute_group){},
		NULL,
	};
	struct group_test_object *object;

	object = group_test_create_object(test, "edge");
	KUNIT_ASSERT_NOT_NULL(test, object);

	KUNIT_EXPECT_EQ(test, 0,
			sysfs_create_group(&object->kobj, empty_groups[0]));
	sysfs_remove_group(&object->kobj, empty_groups[0]);
	KUNIT_EXPECT_EQ(test, 0, sysfs_create_groups(&object->kobj, NULL));
	sysfs_remove_groups(&object->kobj, NULL);

	group_test_init_attribute(&object->attrs[0], "update-a", 0644);
	object->attr_lists[0][0] = &object->attrs[0];
	object->named_group.name = "update-missing";
	object->named_group.attrs = object->attr_lists[0];
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_update_group(&object->kobj,
					   &object->named_group));
	KUNIT_EXPECT_TRUE(test, group_test_node_exists(&object->kobj,
						       "update-missing"));
	sysfs_remove_group(&object->kobj, &object->named_group);

	object->named_group.name = "not-created";
	KUNIT_EXPECT_EQ(test, -ENOENT,
			sysfs_merge_group(&object->kobj, &object->named_group));
	sysfs_remove_group(&object->kobj, &object->named_group);
}

static const char *const group_test_worker_names[GROUP_TEST_WORKERS] = {
	"worker-0",
	"worker-1",
	"worker-2",
	"worker-3",
};

static int group_test_worker(void *data)
{
	struct group_test_worker *worker = data;
	int index;

	atomic_inc(worker->ready);
	while (!atomic_read(worker->start)) {
		if (kthread_should_stop())
			return 0;
		cond_resched();
	}

	for (index = 0; index < GROUP_TEST_ITERATIONS; index++) {
		if (sysfs_create_group(worker->kobj, worker->group)) {
			atomic_inc(worker->errors);
			break;
		}
		sysfs_remove_group(worker->kobj, worker->group);
	}
	atomic_inc(worker->done);
	while (!kthread_should_stop())
		cond_resched();
	return 0;
}

static void group_test_concurrent(struct kunit *test)
{
	struct group_test_object *object;
	struct group_test_worker workers[GROUP_TEST_WORKERS];
	struct task_struct *tasks[GROUP_TEST_WORKERS] = {};
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t start = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t errors = ATOMIC_INIT(0);
	unsigned long deadline;
	int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires concurrent CPUs");
		return;
	}

	object = group_test_create_object(test, "concurrent");
	KUNIT_ASSERT_NOT_NULL(test, object);

	for (index = 0; index < GROUP_TEST_WORKERS; index++) {
		group_test_init_attribute(&object->worker_attrs[index],
					  group_test_worker_names[index], 0644);
		object->attr_lists[0][0] = &object->worker_attrs[index];
		object->worker_groups[index].name =
			group_test_worker_names[index];
		object->worker_groups[index].attrs = object->attr_lists[0];
		workers[index].kobj = &object->kobj;
		workers[index].group = &object->worker_groups[index];
		workers[index].ready = &ready;
		workers[index].start = &start;
		workers[index].done = &done;
		workers[index].errors = &errors;
		tasks[index] = kthread_run(group_test_worker, &workers[index],
					   "device-attr-%d", index);
		if (IS_ERR_OR_NULL(tasks[index])) {
			tasks[index] = NULL;
			KUNIT_FAIL(test, "failed to start worker");
			goto cleanup;
		}
	}

	deadline = jiffies + msecs_to_jiffies(GROUP_TEST_TIMEOUT_MS);
	while (atomic_read(&ready) < GROUP_TEST_WORKERS &&
	       time_before(jiffies, deadline))
		cond_resched();
	if (atomic_read(&ready) != GROUP_TEST_WORKERS) {
		KUNIT_FAIL(test, "workers did not become ready");
		goto cleanup;
	}
	atomic_set(&start, 1);
	while (atomic_read(&done) < GROUP_TEST_WORKERS &&
	       time_before(jiffies, deadline))
		cond_resched();
	if (atomic_read(&done) != GROUP_TEST_WORKERS)
		KUNIT_FAIL(test, "workers did not finish");
	else
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&errors));

cleanup:
	for (index = 0; index < GROUP_TEST_WORKERS; index++) {
		if (tasks[index])
			kthread_stop(tasks[index]);
	}
	for (index = 0; index < GROUP_TEST_WORKERS; index++)
		sysfs_remove_group(&object->kobj,
				   &object->worker_groups[index]);
}

#ifdef CONFIG_RUST_DEVICE_ATTRIBUTE_GROUP_STATE
static noinline void
group_test_failure_create_entries(struct kunit *test,
				  struct group_test_object *object)
{
	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&object->kobj);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUP);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			sysfs_create_group(&object->kobj,
					   &object->named_group));
	KUNIT_EXPECT_EQ(test, 1,
			rust_device_attribute_group_state_test_failure_count());
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&object->kobj,
							"failure-dir"));
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_group(&object->kobj,
					   &object->named_group));

	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&object->kobj);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_REMOVE_GROUP);
	sysfs_remove_group(&object->kobj, &object->named_group);
	KUNIT_EXPECT_EQ(test, 1,
			rust_device_attribute_group_state_test_failure_count());
	KUNIT_EXPECT_TRUE(test,
			  group_test_node_exists(&object->kobj, "failure-dir"));
	sysfs_remove_group(&object->kobj, &object->named_group);

	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&object->kobj);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUP_FILES);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			sysfs_create_group(&object->kobj,
					   &object->named_group));
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&object->kobj,
							"failure-dir"));

	object->groups[1].name = "failure-batch";
	object->groups[1].attrs = object->attr_lists[0];
	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&object->kobj);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_INTERNAL_CREATE_GROUPS);
	KUNIT_EXPECT_EQ(
		test, -ENOMEM,
		sysfs_create_groups(&object->kobj,
				    (const struct attribute_group *const[]){
					    &object->groups[1], NULL }));
	KUNIT_EXPECT_EQ(test, 1,
			rust_device_attribute_group_state_test_failure_count());
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&object->kobj,
							"failure-batch"));

	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&object->kobj);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUPS);
	KUNIT_EXPECT_EQ(
		test, -ENOMEM,
		sysfs_create_groups(&object->kobj,
				    (const struct attribute_group *const[]){
					    &object->groups[1], NULL }));
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&object->kobj,
							"failure-batch"));

	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&object->kobj);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_INTERNAL_CREATE_GROUP);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			sysfs_create_group(&object->kobj,
					   &object->named_group));
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&object->kobj,
							"failure-dir"));

	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_group(&object->kobj,
					   &object->named_group));
	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&object->kobj);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_UPDATE_GROUP);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			sysfs_update_group(&object->kobj,
					   &object->named_group));
	KUNIT_EXPECT_TRUE(test,
			  group_test_node_exists(&object->kobj, "failure-dir"));

	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&object->kobj);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_UPDATE_GROUPS);
	KUNIT_EXPECT_EQ(
		test, -ENOMEM,
		sysfs_update_groups(&object->kobj,
				    (const struct attribute_group *const[]){
					    &object->named_group, NULL }));
}

static noinline void
group_test_failure_merge_entries(struct kunit *test,
				 struct group_test_object *object)
{
	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&object->kobj);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_MERGE_GROUP);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			sysfs_merge_group(&object->kobj, &object->merge_group));
	KUNIT_EXPECT_FALSE(
		test, group_test_group_attr_info(&object->kobj, "failure-dir",
						 "failure-merged", NULL, NULL));
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_merge_group(&object->kobj, &object->merge_group));
	KUNIT_EXPECT_TRUE(
		test, group_test_group_attr_info(&object->kobj, "failure-dir",
						 "failure-merged", NULL, NULL));
	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&object->kobj);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_UNMERGE_GROUP);
	sysfs_unmerge_group(&object->kobj, &object->merge_group);
	KUNIT_EXPECT_TRUE(
		test, group_test_group_attr_info(&object->kobj, "failure-dir",
						 "failure-merged", NULL, NULL));
	sysfs_unmerge_group(&object->kobj, &object->merge_group);
	KUNIT_EXPECT_FALSE(
		test, group_test_group_attr_info(&object->kobj, "failure-dir",
						 "failure-merged", NULL, NULL));
	sysfs_remove_group(&object->kobj, &object->named_group);

	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&object->kobj);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_FIRST_VISIBLE);
	atomic_set(&object->visible_calls, 0);
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_group(&object->kobj,
					   &object->named_group));
	KUNIT_EXPECT_TRUE(test,
			  group_test_node_exists(&object->kobj, "failure-dir"));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&object->visible_calls));
	KUNIT_EXPECT_EQ(test, 1,
			rust_device_attribute_group_state_test_failure_count());
	sysfs_remove_group(&object->kobj, &object->named_group);

	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_group(&object->kobj, &object->groups[0]));
	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&object->kobj);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_REMOVE_GROUP_FILES);
	sysfs_remove_group(&object->kobj, &object->groups[0]);
	KUNIT_EXPECT_TRUE(test,
			  group_test_node_exists(&object->kobj, "failure-a"));
	sysfs_remove_group(&object->kobj, &object->groups[0]);
	KUNIT_EXPECT_FALSE(test,
			   group_test_node_exists(&object->kobj, "failure-a"));

	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_group(&object->kobj, &object->groups[0]));
	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&object->kobj);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_REMOVE_GROUPS);
	sysfs_remove_groups(&object->kobj,
			    (const struct attribute_group *const[]){
				    &object->groups[0], NULL });
	KUNIT_EXPECT_TRUE(test,
			  group_test_node_exists(&object->kobj, "failure-a"));
	sysfs_remove_groups(&object->kobj,
			    (const struct attribute_group *const[]){
				    &object->groups[0], NULL });
	KUNIT_EXPECT_FALSE(test,
			   group_test_node_exists(&object->kobj, "failure-a"));
}

static noinline void
group_test_failure_device_entries(struct kunit *test,
				  struct group_test_device *context)
{
	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&context->dev);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_DEVICE_ADD_ATTRS);
	KUNIT_EXPECT_EQ(test, -ENOMEM, device_add_attrs(&context->dev));
	KUNIT_EXPECT_EQ(test, 1,
			rust_device_attribute_group_state_test_failure_count());
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&context->dev.kobj,
							"class-attr"));

	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&context->dev);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_DEVICE_ADD_GROUPS);
	KUNIT_EXPECT_EQ(test, -ENOMEM, device_add_attrs(&context->dev));
	KUNIT_EXPECT_EQ(test, 1,
			rust_device_attribute_group_state_test_failure_count());
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&context->dev.kobj,
							"class-attr"));
	KUNIT_ASSERT_EQ(test, 0, device_add_attrs(&context->dev));

	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&context->dev);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_DEVICE_REMOVE_ATTRS);
	device_remove_attrs(&context->dev);
	KUNIT_EXPECT_EQ(test, 1,
			rust_device_attribute_group_state_test_failure_count());
	KUNIT_EXPECT_TRUE(test, group_test_node_exists(&context->dev.kobj,
						       "class-attr"));
	KUNIT_EXPECT_TRUE(test, group_test_node_exists(&context->dev.kobj,
						       "removable"));

	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&context->dev);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_DEVICE_REMOVE_GROUPS);
	device_remove_attrs(&context->dev);
	KUNIT_EXPECT_EQ(test, 1,
			rust_device_attribute_group_state_test_failure_count());
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&context->dev.kobj,
							"class-attr"));
	KUNIT_EXPECT_TRUE(test, group_test_node_exists(&context->dev.kobj,
						       "dev-attr"));
	device_remove_attrs(&context->dev);
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&context->dev.kobj,
							"dev-attr"));
}

static noinline void
group_test_failure_devres_entries(struct kunit *test,
				  struct group_test_device *context)
{
	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&context->dev);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_DEVM_ADD_GROUP);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			devm_device_add_group(&context->dev,
					      &context->managed_group));
	KUNIT_EXPECT_FALSE(test, group_test_node_exists(&context->dev.kobj,
							"managed"));
	KUNIT_ASSERT_EQ(test, 0,
			devm_device_add_group(&context->dev,
					      &context->managed_group));

	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&context->dev);
	rust_device_attribute_group_state_test_fail_next(
		RUST_DEVICE_ATTR_GROUP_TEST_DEVM_REMOVE_GROUP);
	KUNIT_ASSERT_EQ(test, 1,
			device_attribute_group_state_test_release_devres(
				&context->dev));
	KUNIT_EXPECT_EQ(test, 1,
			rust_device_attribute_group_state_test_failure_count());
	KUNIT_EXPECT_TRUE(test, group_test_node_exists(&context->dev.kobj,
						       "managed"));
	sysfs_remove_group(&context->dev.kobj, &context->managed_group);
}

static void group_test_failure_recovery(struct kunit *test)
{
	struct group_test_object *object;
	struct group_test_device *context;

	object = group_test_create_object(test, "failure");
	KUNIT_ASSERT_NOT_NULL(test, object);
	group_test_init_attribute(&object->attrs[0], "failure-a", 0644);
	group_test_init_attribute(&object->attrs[1], "failure-b", 0644);
	object->attr_lists[0][0] = &object->attrs[0];
	object->attr_lists[0][1] = &object->attrs[1];
	object->attr_lists[1][0] = &object->attrs[0];
	group_test_init_attribute(&object->merge_attrs[0], "failure-merged",
				  0644);
	object->attr_lists[2][0] = &object->merge_attrs[0];
	object->visible_modes[0] = 0644;
	object->visible_modes[1] = 0644;
	object->named_group.name = "failure-dir";
	object->named_group.attrs = object->attr_lists[0];
	object->named_group.is_visible = group_test_visible;
	object->groups[0].attrs = object->attr_lists[1];
	object->merge_group.name = "failure-dir";
	object->merge_group.attrs = object->attr_lists[2];

	group_test_failure_create_entries(test, object);
	group_test_failure_merge_entries(test, object);

	context = group_test_create_device(test, "failure");
	KUNIT_ASSERT_NOT_NULL(test, context);
	group_test_failure_device_entries(test, context);
	group_test_failure_devres_entries(test, context);
}

static void group_test_trace_order(struct kunit *test)
{
	static const unsigned int named_create[] = {
		RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUP,
		RUST_DEVICE_ATTR_GROUP_TEST_INTERNAL_CREATE_GROUP,
		RUST_DEVICE_ATTR_GROUP_TEST_FIRST_VISIBLE,
		RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUP_FILES,
	};
	static const unsigned int named_remove[] = {
		RUST_DEVICE_ATTR_GROUP_TEST_REMOVE_GROUP,
		RUST_DEVICE_ATTR_GROUP_TEST_REMOVE_GROUP_FILES,
	};
	static const unsigned int batch_create[] = {
		RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUPS,
		RUST_DEVICE_ATTR_GROUP_TEST_INTERNAL_CREATE_GROUPS,
		RUST_DEVICE_ATTR_GROUP_TEST_INTERNAL_CREATE_GROUP,
		RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUP_FILES,
		RUST_DEVICE_ATTR_GROUP_TEST_INTERNAL_CREATE_GROUP,
		RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUP_FILES,
	};
	static const unsigned int device_add[] = {
		RUST_DEVICE_ATTR_GROUP_TEST_DEVICE_ADD_ATTRS,
		RUST_DEVICE_ATTR_GROUP_TEST_DEVICE_ADD_GROUPS,
		RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUPS,
		RUST_DEVICE_ATTR_GROUP_TEST_INTERNAL_CREATE_GROUPS,
		RUST_DEVICE_ATTR_GROUP_TEST_INTERNAL_CREATE_GROUP,
		RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUP_FILES,
		RUST_DEVICE_ATTR_GROUP_TEST_DEVICE_ADD_GROUPS,
		RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUPS,
		RUST_DEVICE_ATTR_GROUP_TEST_INTERNAL_CREATE_GROUPS,
		RUST_DEVICE_ATTR_GROUP_TEST_INTERNAL_CREATE_GROUP,
		RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUP_FILES,
		RUST_DEVICE_ATTR_GROUP_TEST_DEVICE_ADD_GROUPS,
		RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUPS,
		RUST_DEVICE_ATTR_GROUP_TEST_INTERNAL_CREATE_GROUPS,
		RUST_DEVICE_ATTR_GROUP_TEST_INTERNAL_CREATE_GROUP,
		RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUP_FILES,
	};
	const struct attribute_group *batch[3];
	struct group_test_object *object;
	struct group_test_device *context;
	unsigned int index;

	object = group_test_create_object(test, "trace");
	KUNIT_ASSERT_NOT_NULL(test, object);
	group_test_init_attribute(&object->attrs[0], "trace-a", 0644);
	group_test_init_attribute(&object->attrs[1], "trace-b", 0644);
	object->attr_lists[0][0] = &object->attrs[0];
	object->attr_lists[1][0] = &object->attrs[1];
	object->visible_modes[0] = 0644;
	object->named_group.name = "trace-dir";
	object->named_group.attrs = object->attr_lists[0];
	object->named_group.is_visible = group_test_visible;

	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&object->kobj);
	rust_device_attribute_group_state_test_capture(true);
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_group(&object->kobj,
					   &object->named_group));
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(named_create),
			rust_device_attribute_group_state_test_trace_count());
	for (index = 0; index < ARRAY_SIZE(named_create); index++)
		KUNIT_EXPECT_EQ(
			test, named_create[index],
			rust_device_attribute_group_state_test_trace_at(index));

	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&object->kobj);
	rust_device_attribute_group_state_test_capture(true);
	sysfs_remove_group(&object->kobj, &object->named_group);
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(named_remove),
			rust_device_attribute_group_state_test_trace_count());
	for (index = 0; index < ARRAY_SIZE(named_remove); index++)
		KUNIT_EXPECT_EQ(
			test, named_remove[index],
			rust_device_attribute_group_state_test_trace_at(index));

	object->groups[0].attrs = object->attr_lists[0];
	object->groups[1].attrs = object->attr_lists[1];
	batch[0] = &object->groups[0];
	batch[1] = &object->groups[1];
	batch[2] = NULL;
	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&object->kobj);
	rust_device_attribute_group_state_test_capture(true);
	KUNIT_ASSERT_EQ(test, 0, sysfs_create_groups(&object->kobj, batch));
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(batch_create),
			rust_device_attribute_group_state_test_trace_count());
	for (index = 0; index < ARRAY_SIZE(batch_create); index++)
		KUNIT_EXPECT_EQ(
			test, batch_create[index],
			rust_device_attribute_group_state_test_trace_at(index));
	sysfs_remove_groups(&object->kobj, batch);

	context = group_test_create_device(test, "trace");
	KUNIT_ASSERT_NOT_NULL(test, context);
	rust_device_attribute_group_state_test_reset();
	rust_device_attribute_group_state_test_scope(&context->dev);
	rust_device_attribute_group_state_test_capture(true);
	KUNIT_ASSERT_EQ(test, 0, device_add_attrs(&context->dev));
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(device_add),
			rust_device_attribute_group_state_test_trace_count());
	for (index = 0; index < ARRAY_SIZE(device_add); index++)
		KUNIT_EXPECT_EQ(
			test, device_add[index],
			rust_device_attribute_group_state_test_trace_at(index));
	device_remove_attrs(&context->dev);
	rust_device_attribute_group_state_test_reset();
}
#endif

static struct kunit_case group_test_cases[] = {
	KUNIT_CASE(group_test_creation_removal),
	KUNIT_CASE(group_test_visibility_binary_update),
	KUNIT_CASE(group_test_batch_and_merge_rollback),
	KUNIT_CASE(group_test_device_lifecycle),
	KUNIT_CASE(group_test_device_rollback),
	KUNIT_CASE(group_test_managed_group_lifecycle),
	KUNIT_CASE(group_test_edge_conditions),
	KUNIT_CASE(group_test_concurrent),
#ifdef CONFIG_RUST_DEVICE_ATTRIBUTE_GROUP_STATE
	KUNIT_CASE(group_test_failure_recovery),
	KUNIT_CASE(group_test_trace_order),
#endif
	{}
};

static struct kunit_suite group_test_suite = {
	.name = "device-attribute-group-state",
	.suite_init = group_test_suite_init,
	.suite_exit = group_test_suite_exit,
	.test_cases = group_test_cases,
};

kunit_test_suite(group_test_suite);
