/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_DEVICE_ATTRIBUTE_GROUP_STATE_RUST_H
#define _LINUX_DEVICE_ATTRIBUTE_GROUP_STATE_RUST_H

#include <linux/device.h>
#include <linux/sysfs.h>

/*
 * Stable internal entries preserve the C fallback while native Rust directly
 * defines the selected attribute-group state machine.
 */
void sysfs_remove_group_files(struct kobject *kobj, struct kernfs_node *parent,
			      const struct attribute_group *grp);
umode_t sysfs_first_visible(const struct attribute_group *grp,
			    struct kobject *kobj);
int sysfs_create_group_files(struct kernfs_node *parent, struct kobject *kobj,
			     kuid_t uid, kgid_t gid,
			     const struct attribute_group *grp, int update);
int sysfs_internal_create_group(struct kobject *kobj, int update,
				const struct attribute_group *grp);
int sysfs_internal_create_groups(struct kobject *kobj, int update,
				 const struct attribute_group *const *groups);

int device_add_attrs(struct device *dev);
void device_remove_attrs(struct device *dev);
void devm_attr_group_remove(struct device *dev, void *res);

#ifdef CONFIG_RUST_DEVICE_ATTRIBUTE_GROUP_STATE
/*
 * Shared group-layout, callback, sysfs, kernfs, device-layout, devres, and
 * diagnostic primitives retain only one named boundary operation.
 */
const char *
rust_helper_device_attr_group_name(const struct attribute_group *grp);
bool rust_helper_device_attr_group_has_attrs(const struct attribute_group *grp);
const struct attribute *const *
rust_helper_device_attr_group_attrs(const struct attribute_group *grp);
bool rust_helper_device_attr_group_has_bin_attrs(
	const struct attribute_group *grp);
const struct bin_attribute *const *
rust_helper_device_attr_group_bin_attrs(const struct attribute_group *grp);
const char *
rust_helper_device_attr_group_attr_name(const struct attribute *attr);
umode_t rust_helper_device_attr_group_attr_mode(const struct attribute *attr);
const char *
rust_helper_device_attr_group_bin_name(const struct bin_attribute *battr);
umode_t
rust_helper_device_attr_group_bin_mode(const struct bin_attribute *battr);
size_t
rust_helper_device_attr_group_bin_attr_size(const struct bin_attribute *battr);
bool rust_helper_device_attr_group_has_visible(
	const struct attribute_group *grp);
umode_t
rust_helper_device_attr_group_call_visible(const struct attribute_group *grp,
					   struct kobject *kobj,
					   struct attribute *attr, int index);
bool rust_helper_device_attr_group_has_bin_visible(
	const struct attribute_group *grp);
umode_t rust_helper_device_attr_group_call_bin_visible(
	const struct attribute_group *grp, struct kobject *kobj,
	const struct bin_attribute *battr, int index);
bool rust_helper_device_attr_group_has_bin_size(
	const struct attribute_group *grp);
size_t rust_helper_device_attr_group_call_bin_size(
	const struct attribute_group *grp, struct kobject *kobj,
	const struct bin_attribute *battr, int index);
bool rust_helper_device_attr_group_warn_invalid_group(
	const struct kobject *kobj, int update);
void rust_helper_device_attr_group_warn_invalid_mode(const char *name,
						     umode_t mode);
void rust_helper_device_attr_group_warn_duplicate(struct kernfs_node *parent,
						  const char *name);
void rust_helper_device_attr_group_log_no_attrs(const struct kobject *kobj,
						const char *name);
void rust_helper_device_attr_group_log_missing_node(const struct kobject *kobj,
						    const char *name);
void rust_helper_device_attr_group_log_missing_group(const struct kobject *kobj,
						     const char *name);
bool rust_helper_device_attr_group_is_error(const void *ptr);
long rust_helper_device_attr_group_ptr_error(const void *ptr);
struct kernfs_node *
rust_helper_device_attr_group_kobject_sd(struct kobject *kobj);
void rust_helper_device_attr_group_get_ownership(struct kobject *kobj,
						 kuid_t *uid, kgid_t *gid);
int rust_helper_device_attr_group_add_file(struct kernfs_node *parent,
					   const struct attribute *attr,
					   umode_t mode, kuid_t uid,
					   kgid_t gid);
int rust_helper_device_attr_group_add_bin_file(
	struct kernfs_node *parent, const struct bin_attribute *battr,
	umode_t mode, size_t size, kuid_t uid, kgid_t gid);
int rust_helper_device_attr_group_remove_by_name(struct kernfs_node *parent,
						 const char *name);

const struct attribute_group *const *
rust_helper_device_attr_group_class_groups(const struct device *dev);
const struct attribute_group *const *
rust_helper_device_attr_group_type_groups(const struct device *dev);
const struct attribute_group *const *
rust_helper_device_attr_group_dev_groups(const struct device *dev);
bool rust_helper_device_attr_group_needs_online(const struct device *dev);
bool rust_helper_device_attr_group_needs_waiting_supplier(
	const struct device *dev);
bool rust_helper_device_attr_group_needs_removable(const struct device *dev);
bool rust_helper_device_attr_group_has_physical_location(
	const struct device *dev);
bool rust_helper_device_attr_group_add_physical_location(struct device *dev);
const struct attribute_group *
rust_helper_device_attr_group_physical_location_group(void);
void rust_helper_device_attr_group_free_physical_location(struct device *dev);
int rust_helper_device_attr_group_add_online_file(struct device *dev);
void rust_helper_device_attr_group_remove_online_file(struct device *dev);
int rust_helper_device_attr_group_add_waiting_file(struct device *dev);
void rust_helper_device_attr_group_remove_waiting_file(struct device *dev);
int rust_helper_device_attr_group_add_removable_file(struct device *dev);
void rust_helper_device_attr_group_remove_removable_file(struct device *dev);
void *rust_helper_device_attr_group_devres_alloc(
	void (*release)(struct device *, void *));
void rust_helper_device_attr_group_devres_store_group(
	void *devres, const struct attribute_group *grp);
const struct attribute_group *
rust_helper_device_attr_group_devres_group(const void *devres);
void rust_helper_device_attr_group_devres_add(struct device *dev, void *devres);
void rust_helper_device_attr_group_devres_free(void *devres);
void rust_helper_device_attr_group_log_remove(
	const struct device *dev, const struct attribute_group *grp);
#endif /* CONFIG_RUST_DEVICE_ATTRIBUTE_GROUP_STATE */

#ifdef CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST
int device_attribute_group_state_test_release_devres(struct device *dev);

#ifdef CONFIG_RUST_DEVICE_ATTRIBUTE_GROUP_STATE
#define RUST_DEVICE_ATTR_GROUP_TEST_FIRST_VISIBLE 0
#define RUST_DEVICE_ATTR_GROUP_TEST_REMOVE_GROUP_FILES 1
#define RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUP_FILES 2
#define RUST_DEVICE_ATTR_GROUP_TEST_INTERNAL_CREATE_GROUP 3
#define RUST_DEVICE_ATTR_GROUP_TEST_INTERNAL_CREATE_GROUPS 4
#define RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUP 5
#define RUST_DEVICE_ATTR_GROUP_TEST_CREATE_GROUPS 6
#define RUST_DEVICE_ATTR_GROUP_TEST_UPDATE_GROUPS 7
#define RUST_DEVICE_ATTR_GROUP_TEST_UPDATE_GROUP 8
#define RUST_DEVICE_ATTR_GROUP_TEST_REMOVE_GROUP 9
#define RUST_DEVICE_ATTR_GROUP_TEST_REMOVE_GROUPS 10
#define RUST_DEVICE_ATTR_GROUP_TEST_MERGE_GROUP 11
#define RUST_DEVICE_ATTR_GROUP_TEST_UNMERGE_GROUP 12
#define RUST_DEVICE_ATTR_GROUP_TEST_DEVICE_ADD_GROUPS 13
#define RUST_DEVICE_ATTR_GROUP_TEST_DEVICE_REMOVE_GROUPS 14
#define RUST_DEVICE_ATTR_GROUP_TEST_DEVM_ADD_GROUP 15
#define RUST_DEVICE_ATTR_GROUP_TEST_DEVM_REMOVE_GROUP 16
#define RUST_DEVICE_ATTR_GROUP_TEST_DEVICE_ADD_ATTRS 17
#define RUST_DEVICE_ATTR_GROUP_TEST_DEVICE_REMOVE_ATTRS 18

void rust_device_attribute_group_state_test_reset(void);
void rust_device_attribute_group_state_test_scope(const void *object);
void rust_device_attribute_group_state_test_capture(bool enable);
unsigned int rust_device_attribute_group_state_test_count(unsigned int stage);
unsigned int rust_device_attribute_group_state_test_failure_count(void);
void rust_device_attribute_group_state_test_fail_next(unsigned int stage);
unsigned int rust_device_attribute_group_state_test_trace_count(void);
unsigned int
rust_device_attribute_group_state_test_trace_at(unsigned int index);
#endif /* CONFIG_RUST_DEVICE_ATTRIBUTE_GROUP_STATE */
#endif /* CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST */

#endif /* _LINUX_DEVICE_ATTRIBUTE_GROUP_STATE_RUST_H */
