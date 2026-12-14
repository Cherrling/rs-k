// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/errno.h>
#include <linux/fs.h>
#include <linux/jiffies.h>
#include <linux/kobject.h>
#include <linux/kthread.h>
#include <linux/mount.h>
#include <linux/namei.h>
#include <linux/path.h>
#include <linux/sched.h>
#include <linux/string.h>
#include <linux/sysfs-attribute-state-rust.h>
#include <uapi/linux/mount.h>

#include "../../fs/internal.h"

#define SYSFS_TEST_WORKERS 4
#define SYSFS_TEST_ITERATIONS 64
#define SYSFS_TEST_TIMEOUT_MS 30000
#define SYSFS_TEST_BINARY_SIZE 8

enum sysfs_test_stage {
	SYSFS_TEST_FILE_ADD,
	SYSFS_TEST_BIN_ADD,
	SYSFS_TEST_CREATE_FILE,
	SYSFS_TEST_CREATE_FILES,
	SYSFS_TEST_ADD_TO_GROUP,
	SYSFS_TEST_CHMOD,
	SYSFS_TEST_BREAK_PROTECTION,
	SYSFS_TEST_UNBREAK_PROTECTION,
	SYSFS_TEST_REMOVE_FILE,
	SYSFS_TEST_REMOVE_SELF,
	SYSFS_TEST_REMOVE_FILES,
	SYSFS_TEST_REMOVE_FROM_GROUP,
	SYSFS_TEST_CREATE_BIN,
	SYSFS_TEST_REMOVE_BIN,
	SYSFS_TEST_SEQUENCE_SHOW,
	SYSFS_TEST_READ,
	SYSFS_TEST_WRITE,
	SYSFS_TEST_BIN_READ,
	SYSFS_TEST_BIN_WRITE,
	SYSFS_TEST_CONCURRENT,
};

struct sysfs_test_object {
	struct kobject kobj;
	struct attribute normal;
	struct attribute prealloc;
	struct attribute batch_a;
	struct attribute batch_b;
	struct attribute group_initial;
	struct attribute group_extra;
	struct attribute worker_attrs[SYSFS_TEST_WORKERS];
	struct attribute *group_attrs[2];
	struct attribute_group group;
	char value[32];
	char binary[SYSFS_TEST_BINARY_SIZE];
	int show_result;
	int store_result;
	int bin_read_result;
	int bin_write_result;
	bool break_protection;
	bool break_protection_succeeded;
	bool remove_self;
	bool self_remove_succeeded;
	atomic_t releases;
	atomic_t shows;
	atomic_t stores;
	atomic_t bin_reads;
	atomic_t bin_writes;
};

struct sysfs_test_worker {
	struct kobject *kobj;
	struct attribute *attr;
	atomic_t *ready;
	atomic_t *start;
	atomic_t *done;
	atomic_t *errors;
};

static bool sysfs_test_mounted;
static struct path sysfs_test_root;

static int sysfs_test_mkdir(const char *path)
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

static int sysfs_test_rmdir(const char *path)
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

static int sysfs_test_suite_init(struct kunit_suite *suite)
{
	struct path mountpoint;
	int ret;

	ret = sysfs_test_mkdir("/sys");
	if (ret && ret != -EEXIST)
		return ret;

	ret = kern_path("/sys", LOOKUP_FOLLOW, &mountpoint);
	if (ret)
		goto out_rmdir;
	ret = path_mount("sysfs", &mountpoint, "sysfs", 0, NULL);
	path_put(&mountpoint);
	if (ret)
		goto out_rmdir;

	sysfs_test_mounted = true;
	ret = kern_path("/sys", LOOKUP_FOLLOW | LOOKUP_DIRECTORY,
			&sysfs_test_root);
	if (ret) {
		if (!kern_path("/sys", LOOKUP_MOUNTPOINT, &mountpoint))
			path_umount(&mountpoint, MNT_DETACH);
		sysfs_test_mounted = false;
		goto out_rmdir;
	}
	return 0;

out_rmdir:
	sysfs_test_rmdir("/sys");
	return ret;
}

static void sysfs_test_suite_exit(struct kunit_suite *suite)
{
	if (sysfs_test_mounted) {
		path_umount(&sysfs_test_root, MNT_DETACH);
		sysfs_test_mounted = false;
	}
	sysfs_test_rmdir("/sys");
}

static const char *const sysfs_test_worker_names[SYSFS_TEST_WORKERS] = {
	"worker-0",
	"worker-1",
	"worker-2",
	"worker-3",
};

static struct sysfs_test_object *sysfs_test_object(struct kobject *kobj)
{
	return container_of(kobj, struct sysfs_test_object, kobj);
}

static ssize_t sysfs_test_show(struct kobject *kobj, struct attribute *attr,
			       char *buf)
{
	struct sysfs_test_object *object = sysfs_test_object(kobj);

	(void)attr;
	atomic_inc(&object->shows);
	if (object->show_result)
		return object->show_result;
	return sysfs_emit(buf, "%s\n", object->value);
}

static ssize_t sysfs_test_store(struct kobject *kobj, struct attribute *attr,
				const char *buf, size_t count)
{
	struct sysfs_test_object *object = sysfs_test_object(kobj);

	(void)attr;
	atomic_inc(&object->stores);
	if (object->store_result)
		return object->store_result;
	if (object->break_protection) {
		struct kernfs_node *kn;

		kn = sysfs_break_active_protection(kobj, attr);
		object->break_protection_succeeded = !!kn;
		if (kn)
			sysfs_unbreak_active_protection(kn);
	}
	if (object->remove_self)
		object->self_remove_succeeded =
			sysfs_remove_file_self(kobj, attr);
	if (count >= sizeof(object->value))
		return -EINVAL;
	memcpy(object->value, buf, count);
	object->value[count] = '\0';
	return count;
}

static ssize_t sysfs_test_bin_read(struct file *file, struct kobject *kobj,
				   const struct bin_attribute *attr, char *buf,
				   loff_t off, size_t count)
{
	struct sysfs_test_object *object = sysfs_test_object(kobj);

	(void)file;
	(void)attr;
	atomic_inc(&object->bin_reads);
	if (object->bin_read_result)
		return object->bin_read_result;
	memcpy(buf, object->binary + off, count);
	return count;
}

static ssize_t sysfs_test_bin_write(struct file *file, struct kobject *kobj,
				    const struct bin_attribute *attr, char *buf,
				    loff_t off, size_t count)
{
	struct sysfs_test_object *object = sysfs_test_object(kobj);

	(void)file;
	(void)attr;
	atomic_inc(&object->bin_writes);
	if (object->bin_write_result)
		return object->bin_write_result;
	memcpy(object->binary + off, buf, count);
	return count;
}

static void sysfs_test_release(struct kobject *kobj)
{
	struct sysfs_test_object *object = sysfs_test_object(kobj);

	atomic_inc(&object->releases);
}

static const struct sysfs_ops sysfs_test_ops = {
	.show = sysfs_test_show,
	.store = sysfs_test_store,
};

static const struct kobj_type sysfs_test_ktype = {
	.release = sysfs_test_release,
	.sysfs_ops = &sysfs_test_ops,
};

static const struct bin_attribute sysfs_test_battr = {
	.attr = {
		.name = "binary",
		.mode = 0644,
	},
	.size = SYSFS_TEST_BINARY_SIZE,
	.read = sysfs_test_bin_read,
	.write = sysfs_test_bin_write,
};

static void sysfs_test_init_attribute(struct attribute *attr, const char *name,
				      umode_t mode)
{
	attr->name = name;
	attr->mode = mode;
}

static void sysfs_test_cleanup(void *data)
{
	struct sysfs_test_object *object = data;

	if (object->kobj.state_in_sysfs)
		kobject_del(&object->kobj);
	kobject_put(&object->kobj);
}

static struct sysfs_test_object *sysfs_test_create_object(struct kunit *test,
							  const char *name)
{
	struct sysfs_test_object *object;
	int ret;

	object = kunit_kzalloc(test, sizeof(*object), GFP_KERNEL);
	if (!object)
		return NULL;
	atomic_set(&object->releases, 0);
	atomic_set(&object->shows, 0);
	atomic_set(&object->stores, 0);
	atomic_set(&object->bin_reads, 0);
	atomic_set(&object->bin_writes, 0);
	strscpy(object->value, "value", sizeof(object->value));
	memcpy(object->binary, "ABCDEFGH", sizeof(object->binary));

	kobject_init(&object->kobj, &sysfs_test_ktype);

	sysfs_test_init_attribute(&object->normal, "normal", 0644);
	sysfs_test_init_attribute(&object->prealloc, "prealloc",
				  SYSFS_PREALLOC | 0644);
	sysfs_test_init_attribute(&object->batch_a, "batch-a", 0644);
	sysfs_test_init_attribute(&object->batch_b, "batch-b", 0644);
	sysfs_test_init_attribute(&object->group_initial, "initial", 0644);
	sysfs_test_init_attribute(&object->group_extra, "extra", 0644);
	object->group_attrs[0] = &object->group_initial;
	object->group.name = "group";
	object->group.attrs = object->group_attrs;

	ret = kobject_add(&object->kobj, kernel_kobj, "sysfs-attribute-%s",
			  name);
	if (ret) {
		kobject_put(&object->kobj);
		return NULL;
	}
	if (kunit_add_action_or_reset(test, sysfs_test_cleanup, object)) {
		kobject_del(&object->kobj);
		kobject_put(&object->kobj);
		return NULL;
	}
	return object;
}

static bool sysfs_test_find_node(struct kobject *kobj, const char *name)
{
	struct kernfs_node *kn;

	kn = kernfs_find_and_get(kobj->sd, name);
	if (!kn)
		return false;
	kernfs_put(kn);
	return true;
}

static struct file *sysfs_test_open(struct kobject *kobj, const char *name,
				    int flags)
{
	struct file *file;
	char *path;
	char *relative_path;

	path = kobject_get_path(kobj, GFP_KERNEL);
	if (!path)
		return ERR_PTR(-ENOMEM);
	relative_path = kasprintf(GFP_KERNEL, "%s/%s", path + 1, name);
	kfree(path);
	if (!relative_path)
		return ERR_PTR(-ENOMEM);
	file = file_open_root(&sysfs_test_root, relative_path, flags, 0);
	kfree(relative_path);
	return file;
}

static void sysfs_test_close_file(struct file *file)
{
	if (!IS_ERR_OR_NULL(file))
		filp_close(file, NULL);
}

static void sysfs_test_create_duplicate_remove(struct kunit *test)
{
	struct sysfs_test_object *object;
	u32 count;

	object = sysfs_test_create_object(test, "create");
	KUNIT_ASSERT_NOT_NULL(test, object);
	rust_sysfs_attribute_test_reset();

	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_file(&object->kobj, &object->normal));
	KUNIT_EXPECT_TRUE(test, sysfs_test_find_node(&object->kobj, "normal"));
	KUNIT_EXPECT_EQ(test, -EEXIST,
			sysfs_create_file(&object->kobj, &object->normal));
	KUNIT_EXPECT_EQ(test, 2,
			rust_sysfs_attribute_test_count(SYSFS_TEST_FILE_ADD));

	sysfs_remove_file(&object->kobj, &object->normal);
	KUNIT_EXPECT_FALSE(test, sysfs_test_find_node(&object->kobj, "normal"));
	sysfs_remove_file(&object->kobj, &object->normal);
	count = rust_sysfs_attribute_test_count(SYSFS_TEST_REMOVE_FILE);
	KUNIT_EXPECT_EQ(test, 2, count);
}

static void sysfs_test_batch_rollback(struct kunit *test)
{
	const struct attribute *attrs[] = {
		&(struct attribute){ .name = "batch-a", .mode = 0644 },
		&(struct attribute){ .name = "batch-b", .mode = 0644 },
		NULL,
	};
	struct sysfs_test_object *object;
	struct attribute blocker = {
		.name = "batch-b",
		.mode = 0644,
	};

	object = sysfs_test_create_object(test, "batch");
	KUNIT_ASSERT_NOT_NULL(test, object);
	KUNIT_ASSERT_EQ(test, 0, sysfs_create_file(&object->kobj, &blocker));
	KUNIT_EXPECT_EQ(test, -EEXIST,
			sysfs_create_files(&object->kobj, attrs));
	KUNIT_EXPECT_FALSE(test,
			   sysfs_test_find_node(&object->kobj, "batch-a"));
	KUNIT_EXPECT_FALSE(test,
			   sysfs_test_find_node(&object->kobj, "batch-b"));
	sysfs_remove_file(&object->kobj, &blocker);
}

static void sysfs_test_batch_success(struct kunit *test)
{
	const struct attribute *attrs[] = {
		&(struct attribute){ .name = "batch-success-a", .mode = 0644 },
		&(struct attribute){ .name = "batch-success-b", .mode = 0644 },
		NULL,
	};
	struct sysfs_test_object *object;
	u32 create_count;
	u32 remove_count;

	object = sysfs_test_create_object(test, "batch-success");
	KUNIT_ASSERT_NOT_NULL(test, object);
	rust_sysfs_attribute_test_reset();
	KUNIT_ASSERT_EQ(test, 0, sysfs_create_files(&object->kobj, attrs));
	KUNIT_EXPECT_TRUE(test, sysfs_test_find_node(&object->kobj,
						     "batch-success-a"));
	KUNIT_EXPECT_TRUE(test, sysfs_test_find_node(&object->kobj,
						     "batch-success-b"));
	sysfs_remove_files(&object->kobj, attrs);
	KUNIT_EXPECT_FALSE(test, sysfs_test_find_node(&object->kobj,
						      "batch-success-a"));
	KUNIT_EXPECT_FALSE(test, sysfs_test_find_node(&object->kobj,
						      "batch-success-b"));
	create_count = rust_sysfs_attribute_test_count(SYSFS_TEST_CREATE_FILES);
	remove_count = rust_sysfs_attribute_test_count(SYSFS_TEST_REMOVE_FILES);
	KUNIT_EXPECT_EQ(test, 1, create_count);
	KUNIT_EXPECT_EQ(test, 1, remove_count);
}

static void sysfs_test_sequence_show(struct kunit *test)
{
	struct sysfs_test_object *object;
	struct file *file;
	char buf[32] = {};
	loff_t pos = 0;
	ssize_t ret;
	u32 count;

	object = sysfs_test_create_object(test, "sequence");
	KUNIT_ASSERT_NOT_NULL(test, object);
	rust_sysfs_attribute_test_reset();
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_file(&object->kobj, &object->normal));
	file = sysfs_test_open(&object->kobj, "normal", O_RDONLY);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));

	ret = kernel_read(file, buf, sizeof(buf) - 1, &pos);
	KUNIT_EXPECT_EQ(test, 6, (int)ret);
	KUNIT_EXPECT_STREQ(test, buf, "value\n");
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&object->shows));
	count = rust_sysfs_attribute_test_count(SYSFS_TEST_SEQUENCE_SHOW);
	KUNIT_EXPECT_EQ(test, 1, count);
	sysfs_test_close_file(file);
}

static void sysfs_test_prealloc_read(struct kunit *test)
{
	struct sysfs_test_object *object;
	struct file *file;
	char buf[32] = {};
	loff_t pos = 0;
	ssize_t ret;

	object = sysfs_test_create_object(test, "prealloc");
	KUNIT_ASSERT_NOT_NULL(test, object);
	rust_sysfs_attribute_test_reset();
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_file(&object->kobj, &object->prealloc));
	file = sysfs_test_open(&object->kobj, "prealloc", O_RDONLY);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));

	ret = kernel_read(file, buf, sizeof(buf) - 1, &pos);
	KUNIT_EXPECT_EQ(test, 6, (int)ret);
	KUNIT_EXPECT_STREQ(test, buf, "value\n");
	KUNIT_EXPECT_EQ(test, 1,
			rust_sysfs_attribute_test_count(SYSFS_TEST_READ));
	sysfs_test_close_file(file);
}

static void sysfs_test_write(struct kunit *test)
{
	struct sysfs_test_object *object;
	struct file *file;
	static const char source[] = "stored";
	loff_t pos = 0;
	ssize_t ret;

	object = sysfs_test_create_object(test, "write");
	KUNIT_ASSERT_NOT_NULL(test, object);
	rust_sysfs_attribute_test_reset();
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_file(&object->kobj, &object->normal));
	file = sysfs_test_open(&object->kobj, "normal", O_WRONLY);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));

	ret = kernel_write(file, source, sizeof(source) - 1, &pos);
	KUNIT_EXPECT_EQ(test, sizeof(source) - 1, (size_t)ret);
	KUNIT_EXPECT_STREQ(test, object->value, source);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&object->stores));
	KUNIT_EXPECT_EQ(test, 1,
			rust_sysfs_attribute_test_count(SYSFS_TEST_WRITE));
	sysfs_test_close_file(file);
}

static void sysfs_test_binary_io(struct kunit *test)
{
	struct sysfs_test_object *object;
	struct file *file;
	char read_buf[4] = {};
	static const char write_buf[] = "xy";
	loff_t pos = 0;
	ssize_t ret;

	object = sysfs_test_create_object(test, "binary");
	KUNIT_ASSERT_NOT_NULL(test, object);
	rust_sysfs_attribute_test_reset();
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_bin_file(&object->kobj,
					      &sysfs_test_battr));
	file = sysfs_test_open(&object->kobj, "binary", O_RDWR);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));

	ret = kernel_read(file, read_buf, sizeof(read_buf), &pos);
	KUNIT_EXPECT_EQ(test, sizeof(read_buf), (size_t)ret);
	KUNIT_EXPECT_MEMEQ(test, read_buf, "ABCD", sizeof(read_buf));
	pos = 2;
	ret = kernel_write(file, write_buf, sizeof(write_buf) - 1, &pos);
	KUNIT_EXPECT_EQ(test, sizeof(write_buf) - 1, (size_t)ret);
	KUNIT_EXPECT_MEMEQ(test, object->binary, "ABxyEFGH",
			   sizeof(object->binary));
	KUNIT_EXPECT_EQ(test, 1,
			rust_sysfs_attribute_test_count(SYSFS_TEST_BIN_READ));
	KUNIT_EXPECT_EQ(test, 1,
			rust_sysfs_attribute_test_count(SYSFS_TEST_BIN_WRITE));

	pos = sizeof(object->binary);
	ret = kernel_read(file, read_buf, sizeof(read_buf), &pos);
	KUNIT_EXPECT_EQ(test, 0, (int)ret);
	ret = kernel_write(file, write_buf, sizeof(write_buf) - 1, &pos);
	KUNIT_EXPECT_EQ(test, -EFBIG, (int)ret);
	sysfs_test_close_file(file);
}

static void sysfs_test_chmod(struct kunit *test)
{
	struct sysfs_test_object *object;
	struct kernfs_node *kn;
	int ret;

	object = sysfs_test_create_object(test, "chmod");
	KUNIT_ASSERT_NOT_NULL(test, object);
	rust_sysfs_attribute_test_reset();
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_file(&object->kobj, &object->normal));
	ret = sysfs_chmod_file(&object->kobj, &object->normal, 0600);
	KUNIT_EXPECT_EQ(test, 0, ret);
	kn = kernfs_find_and_get(object->kobj.sd, "normal");
	KUNIT_ASSERT_NOT_NULL(test, kn);
	KUNIT_EXPECT_EQ(test, 0600, kn->mode & 0777);
	kernfs_put(kn);
	KUNIT_EXPECT_EQ(test, 1,
			rust_sysfs_attribute_test_count(SYSFS_TEST_CHMOD));
}

static void sysfs_test_group_add_remove(struct kunit *test)
{
	struct sysfs_test_object *object;
	u32 add_count;
	u32 remove_count;

	object = sysfs_test_create_object(test, "group");
	KUNIT_ASSERT_NOT_NULL(test, object);
	rust_sysfs_attribute_test_reset();
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_group(&object->kobj, &object->group));
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_add_file_to_group(&object->kobj,
						&object->group_extra, "group"));
	add_count = rust_sysfs_attribute_test_count(SYSFS_TEST_ADD_TO_GROUP);
	KUNIT_EXPECT_EQ(test, 1, add_count);
	sysfs_remove_file_from_group(&object->kobj, &object->group_extra,
				     "group");
	remove_count =
		rust_sysfs_attribute_test_count(SYSFS_TEST_REMOVE_FROM_GROUP);
	KUNIT_EXPECT_EQ(test, 1, remove_count);
	sysfs_remove_group(&object->kobj, &object->group);
	KUNIT_EXPECT_FALSE(test, sysfs_test_find_node(&object->kobj, "group"));
}

static void sysfs_test_group_null(struct kunit *test)
{
	struct sysfs_test_object *object;
	u32 count;

	object = sysfs_test_create_object(test, "group-null");
	KUNIT_ASSERT_NOT_NULL(test, object);
	rust_sysfs_attribute_test_reset();
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_add_file_to_group(&object->kobj, &object->normal,
						NULL));
	KUNIT_EXPECT_TRUE(test, sysfs_test_find_node(&object->kobj, "normal"));
	sysfs_remove_file_from_group(&object->kobj, &object->normal, NULL);
	KUNIT_EXPECT_FALSE(test, sysfs_test_find_node(&object->kobj, "normal"));
	count = rust_sysfs_attribute_test_count(SYSFS_TEST_REMOVE_FROM_GROUP);
	KUNIT_EXPECT_EQ(test, 1, count);
}

static void sysfs_test_active_protection(struct kunit *test)
{
	struct sysfs_test_object *object;
	struct file *file;
	loff_t pos = 0;
	ssize_t ret;
	u32 break_count;
	u32 unbreak_count;

	object = sysfs_test_create_object(test, "protection");
	KUNIT_ASSERT_NOT_NULL(test, object);
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_file(&object->kobj, &object->normal));
	object->break_protection = true;
	file = sysfs_test_open(&object->kobj, "normal", O_WRONLY);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	ret = kernel_write(file, "x", 1, &pos);
	KUNIT_EXPECT_EQ(test, 1, (int)ret);
	sysfs_test_close_file(file);
	KUNIT_EXPECT_TRUE(test, object->break_protection_succeeded);
	break_count =
		rust_sysfs_attribute_test_count(SYSFS_TEST_BREAK_PROTECTION);
	unbreak_count =
		rust_sysfs_attribute_test_count(SYSFS_TEST_UNBREAK_PROTECTION);
	KUNIT_EXPECT_EQ(test, 1, break_count);
	KUNIT_EXPECT_EQ(test, 1, unbreak_count);
}

static void sysfs_test_self_remove(struct kunit *test)
{
	struct sysfs_test_object *object;
	struct file *file;
	loff_t pos = 0;
	ssize_t ret;
	u32 count;

	object = sysfs_test_create_object(test, "self-remove");
	KUNIT_ASSERT_NOT_NULL(test, object);
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_file(&object->kobj, &object->normal));
	object->remove_self = true;
	file = sysfs_test_open(&object->kobj, "normal", O_WRONLY);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	ret = kernel_write(file, "x", 1, &pos);
	KUNIT_EXPECT_EQ(test, 1, (int)ret);
	sysfs_test_close_file(file);
	KUNIT_EXPECT_TRUE(test, object->self_remove_succeeded);
	KUNIT_EXPECT_FALSE(test, sysfs_test_find_node(&object->kobj, "normal"));
	count = rust_sysfs_attribute_test_count(SYSFS_TEST_REMOVE_SELF);
	KUNIT_EXPECT_EQ(test, 1, count);
}

static void sysfs_test_failure_injection(struct kunit *test)
{
	struct sysfs_test_object *object;

	object = sysfs_test_create_object(test, "failure");
	KUNIT_ASSERT_NOT_NULL(test, object);
	rust_sysfs_attribute_test_reset();

	rust_sysfs_attribute_test_fail_next(SYSFS_TEST_CREATE_FILE);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			sysfs_create_file(&object->kobj, &object->normal));
	KUNIT_EXPECT_EQ(test, 1, rust_sysfs_attribute_test_failure_count());
	KUNIT_EXPECT_FALSE(test, sysfs_test_find_node(&object->kobj, "normal"));
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_file(&object->kobj, &object->normal));

	rust_sysfs_attribute_test_fail_next(SYSFS_TEST_CREATE_BIN);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			sysfs_create_bin_file(&object->kobj,
					      &sysfs_test_battr));
	KUNIT_EXPECT_EQ(test, 2, rust_sysfs_attribute_test_failure_count());
	KUNIT_EXPECT_FALSE(test, sysfs_test_find_node(&object->kobj, "binary"));
}

static void sysfs_test_callback_errors(struct kunit *test)
{
	struct sysfs_test_object *object;
	struct file *file;
	char buf[8];
	loff_t pos = 0;
	ssize_t ret;

	object = sysfs_test_create_object(test, "callback-errors");
	KUNIT_ASSERT_NOT_NULL(test, object);
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_file(&object->kobj, &object->normal));
	object->show_result = -EIO;
	file = sysfs_test_open(&object->kobj, "normal", O_RDONLY);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	ret = kernel_read(file, buf, sizeof(buf), &pos);
	KUNIT_EXPECT_EQ(test, -EIO, (int)ret);
	sysfs_test_close_file(file);

	object->store_result = -EPERM;
	file = sysfs_test_open(&object->kobj, "normal", O_WRONLY);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	pos = 0;
	ret = kernel_write(file, "x", 1, &pos);
	KUNIT_EXPECT_EQ(test, -EPERM, (int)ret);
	sysfs_test_close_file(file);
}

static void sysfs_test_bin_callback_errors(struct kunit *test)
{
	struct sysfs_test_object *object;
	struct file *file;
	char buf[4];
	loff_t pos = 0;
	ssize_t ret;

	object = sysfs_test_create_object(test, "bin-callback-errors");
	KUNIT_ASSERT_NOT_NULL(test, object);
	KUNIT_ASSERT_EQ(test, 0,
			sysfs_create_bin_file(&object->kobj,
					      &sysfs_test_battr));
	object->bin_read_result = -EIO;
	object->bin_write_result = -EIO;
	file = sysfs_test_open(&object->kobj, "binary", O_RDWR);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	ret = kernel_read(file, buf, sizeof(buf), &pos);
	KUNIT_EXPECT_EQ(test, -EIO, (int)ret);
	pos = 0;
	ret = kernel_write(file, "x", 1, &pos);
	KUNIT_EXPECT_EQ(test, -EIO, (int)ret);
	sysfs_test_close_file(file);
}

static int sysfs_test_worker(void *data)
{
	struct sysfs_test_worker *worker = data;
	int index;

	atomic_inc(worker->ready);
	while (!atomic_read(worker->start)) {
		if (kthread_should_stop())
			return 0;
		cond_resched();
	}

	for (index = 0; index < SYSFS_TEST_ITERATIONS; index++) {
		if (sysfs_create_file(worker->kobj, worker->attr)) {
			atomic_inc(worker->errors);
			break;
		}
		rust_sysfs_attribute_test_observe_concurrent();
		sysfs_remove_file(worker->kobj, worker->attr);
	}
	atomic_inc(worker->done);
	while (!kthread_should_stop())
		cond_resched();
	return 0;
}

static void sysfs_test_concurrent(struct kunit *test)
{
	struct sysfs_test_object *object;
	struct sysfs_test_worker workers[SYSFS_TEST_WORKERS];
	struct task_struct *tasks[SYSFS_TEST_WORKERS] = {};
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t start = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t errors = ATOMIC_INIT(0);
	unsigned long deadline;
	int index;

	object = sysfs_test_create_object(test, "concurrent");
	KUNIT_ASSERT_NOT_NULL(test, object);
	rust_sysfs_attribute_test_reset();
	for (index = 0; index < SYSFS_TEST_WORKERS; index++) {
		sysfs_test_init_attribute(&object->worker_attrs[index],
					  sysfs_test_worker_names[index], 0644);
		workers[index].kobj = &object->kobj;
		workers[index].attr = &object->worker_attrs[index];
		workers[index].ready = &ready;
		workers[index].start = &start;
		workers[index].done = &done;
		workers[index].errors = &errors;
		tasks[index] = kthread_run(sysfs_test_worker, &workers[index],
					   "sysfs-attr-%d", index);
		if (IS_ERR_OR_NULL(tasks[index])) {
			tasks[index] = NULL;
			KUNIT_FAIL(test,
				   "failed to start sysfs attribute worker");
			goto cleanup;
		}
	}

	deadline = jiffies + msecs_to_jiffies(SYSFS_TEST_TIMEOUT_MS);
	while (atomic_read(&ready) < SYSFS_TEST_WORKERS &&
	       time_before(jiffies, deadline))
		cond_resched();
	if (atomic_read(&ready) != SYSFS_TEST_WORKERS) {
		KUNIT_FAIL(test,
			   "sysfs attribute workers did not become ready");
		goto cleanup;
	}
	atomic_set(&start, 1);
	while (atomic_read(&done) < SYSFS_TEST_WORKERS &&
	       time_before(jiffies, deadline))
		cond_resched();
	if (atomic_read(&done) != SYSFS_TEST_WORKERS)
		KUNIT_FAIL(test, "sysfs attribute workers did not finish");
	else
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&errors));

cleanup:
	for (index = 0; index < SYSFS_TEST_WORKERS; index++) {
		if (tasks[index])
			kthread_stop(tasks[index]);
	}
	KUNIT_EXPECT_GE(test,
			rust_sysfs_attribute_test_count(SYSFS_TEST_CONCURRENT),
			SYSFS_TEST_WORKERS * SYSFS_TEST_ITERATIONS);
}

static struct kunit_case sysfs_attribute_state_test_cases[] = {
	KUNIT_CASE(sysfs_test_create_duplicate_remove),
	KUNIT_CASE(sysfs_test_batch_rollback),
	KUNIT_CASE(sysfs_test_batch_success),
	KUNIT_CASE(sysfs_test_sequence_show),
	KUNIT_CASE(sysfs_test_prealloc_read),
	KUNIT_CASE(sysfs_test_write),
	KUNIT_CASE(sysfs_test_binary_io),
	KUNIT_CASE(sysfs_test_chmod),
	KUNIT_CASE(sysfs_test_group_add_remove),
	KUNIT_CASE(sysfs_test_group_null),
	KUNIT_CASE(sysfs_test_active_protection),
	KUNIT_CASE(sysfs_test_self_remove),
	KUNIT_CASE(sysfs_test_failure_injection),
	KUNIT_CASE(sysfs_test_callback_errors),
	KUNIT_CASE(sysfs_test_bin_callback_errors),
	KUNIT_CASE(sysfs_test_concurrent),
	{}
};

static struct kunit_suite sysfs_attribute_state_test_suite = {
	.name = "sysfs-attribute-state",
	.suite_init = sysfs_test_suite_init,
	.suite_exit = sysfs_test_suite_exit,
	.test_cases = sysfs_attribute_state_test_cases,
};

kunit_test_suite(sysfs_attribute_state_test_suite);
