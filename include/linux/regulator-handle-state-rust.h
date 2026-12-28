/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_REGULATOR_HANDLE_STATE_RUST_H
#define _LINUX_REGULATOR_HANDLE_STATE_RUST_H

#include <linux/device.h>
#include <linux/device/devres.h>
#include <linux/fs.h>
#include <linux/list.h>
#include <linux/regulator/consumer.h>
#include <linux/regulator/driver.h>
#include <linux/suspend.h>
#include <linux/types.h>

#define REGULATOR_STATES_NUM (PM_SUSPEND_MAX + 1)

struct regulator_voltage {
	int min_uV;
	int max_uV;
};

/*
 * The consumer handle is private to the regulator core and native Rust
 * implementation. Keeping the authoritative layout here prevents native Rust
 * from depending on a parallel representation.
 */
struct regulator {
	struct device *dev;
	struct list_head list;
	unsigned int always_on : 1;
	unsigned int bypass : 1;
	unsigned int device_link : 1;
	int uA_load;
	unsigned int enable_count;
	unsigned int deferred_disables;
	struct regulator_voltage voltage[REGULATOR_STATES_NUM];
	const char *supply_name;
	struct device_attribute dev_attr;
	struct regulator_dev *rdev;
	struct dentry *debugfs;
};

enum regulator_get_type {
	NORMAL_GET,
	EXCLUSIVE_GET,
	OPTIONAL_GET,
	MAX_GET_TYPE
};

struct regulator_bulk_devres {
	struct regulator_bulk_data *consumers;
	int num_consumers;
};

int _regulator_get_common_check(struct device *dev, const char *id,
				enum regulator_get_type get_type);
struct regulator *_regulator_get_common(struct regulator_dev *rdev,
					struct device *dev, const char *id,
					enum regulator_get_type get_type);
struct regulator *_regulator_get(struct device *dev, const char *id,
				 enum regulator_get_type get_type);
int _regulator_bulk_get(struct device *dev, int num_consumers,
			struct regulator_bulk_data *consumers,
			enum regulator_get_type get_type);

#ifdef CONFIG_RUST_REGULATOR_HANDLE_STATE

struct regulator *create_regulator(struct regulator_dev *rdev,
				   struct device *dev, const char *supply_name);
void destroy_regulator(struct regulator *regulator);
void _regulator_put(struct regulator *regulator);
struct regulator *_devm_regulator_get(struct device *dev, const char *id,
				      enum regulator_get_type get_type);
int _devm_regulator_bulk_get(struct device *dev, int num_consumers,
			     struct regulator_bulk_data *consumers,
			     enum regulator_get_type get_type);

void *rust_helper_regulator_handle_err_ptr(int error);
bool rust_helper_regulator_handle_ptr_is_err(const void *ptr);
bool rust_helper_regulator_handle_ptr_is_err_or_null(const void *ptr);
long rust_helper_regulator_handle_ptr_err(const void *ptr);
bool rust_helper_regulator_handle_warn_on(bool condition);
bool rust_helper_regulator_handle_have_full_constraints(void);
struct regulator_dev *rust_helper_regulator_handle_dummy_rdev(void);
struct regulator_dev *
rust_helper_regulator_handle_dev_lookup(struct device *dev, const char *supply);
int rust_helper_regulator_handle_resolve_supply(struct regulator_dev *rdev);

void rust_helper_regulator_handle_list_lock(void);
void rust_helper_regulator_handle_list_unlock(void);
void rust_helper_regulator_handle_rdev_lock(struct regulator_dev *rdev);
void rust_helper_regulator_handle_rdev_unlock(struct regulator_dev *rdev);
void rust_helper_regulator_handle_assert_list_locked(void);
void rust_helper_regulator_handle_assert_rdev_locked(struct regulator_dev *rdev);
void rust_helper_regulator_handle_list_add(struct regulator *regulator);
void rust_helper_regulator_handle_list_del(struct regulator *regulator);
void rust_helper_regulator_handle_mark_always_on(struct regulator *regulator);
bool rust_helper_regulator_handle_device_link(const struct regulator *regulator);
void rust_helper_regulator_handle_set_device_link(struct regulator *regulator);

const char *rust_helper_regulator_handle_alloc_name(struct device *dev,
						    const char *id);
struct regulator *rust_helper_regulator_handle_alloc(void);
void rust_helper_regulator_handle_free_name(const char *name);
void rust_helper_regulator_handle_free(struct regulator *regulator);

bool rust_helper_regulator_handle_module_get(struct module *owner);
void rust_helper_regulator_handle_module_put(struct module *owner);
void rust_helper_regulator_handle_device_get(struct device *dev);
void rust_helper_regulator_handle_device_put(struct device *dev);

void rust_helper_regulator_handle_link_and_create_debugfs(
	struct regulator *regulator, struct regulator_dev *rdev,
	struct device *dev);
int rust_helper_regulator_handle_rdev_is_enabled(struct regulator_dev *rdev);
bool rust_helper_regulator_handle_ops_status_valid(struct regulator_dev *rdev);
void rust_helper_regulator_handle_debugfs_remove(struct regulator *regulator);
bool rust_helper_regulator_handle_device_link_add(struct device *dev,
						  struct regulator_dev *rdev);
void rust_helper_regulator_handle_device_link_remove(
	struct regulator *regulator);
void rust_helper_regulator_handle_sysfs_remove(struct regulator *regulator);

void rust_helper_regulator_handle_log_invalid_type(struct device *dev,
						   int get_type);
void rust_helper_regulator_handle_log_invalid_id(struct device *dev);
void rust_helper_regulator_handle_log_incomplete_constraints(struct device *dev,
							     const char *id);
void rust_helper_regulator_handle_log_dummy(struct device *dev, const char *id);
void rust_helper_regulator_handle_log_dummy_exclusive(struct device *dev,
						      const char *id);
int rust_helper_regulator_handle_dev_err_probe(struct device *dev, int ret,
					       const char *supply);
int rust_helper_regulator_handle_set_load(struct regulator *regulator,
					  int load_uA);
int rust_helper_regulator_handle_enable_supply(struct regulator *supply);

struct regulator **rust_helper_regulator_handle_devres_alloc_single(void);
void rust_helper_regulator_handle_devres_add_single(struct device *dev,
						    struct regulator **res);
struct regulator_bulk_devres *
rust_helper_regulator_handle_devres_alloc_bulk(void);
void rust_helper_regulator_handle_devres_add_bulk(
	struct device *dev, struct regulator_bulk_devres *res);
void rust_helper_regulator_handle_devres_free(void *res);
int rust_helper_regulator_handle_devres_release_single(
	struct device *dev, struct regulator *regulator);
int rust_helper_regulator_handle_devres_release_bulk(
	struct regulator_bulk_data *consumers);
struct regulator_bulk_data *rust_helper_regulator_handle_devres_copy_bulk(
	struct device *dev, int num_consumers,
	const struct regulator_bulk_data *consumers);

#endif /* CONFIG_RUST_REGULATOR_HANDLE_STATE */

#ifdef CONFIG_REGULATOR_HANDLE_STATE_KUNIT_TEST

#define RUST_REGULATOR_HANDLE_STAGE_GET_ENTRY 0
#define RUST_REGULATOR_HANDLE_STAGE_EXCLUSIVE_GET_ENTRY 1
#define RUST_REGULATOR_HANDLE_STAGE_OPTIONAL_GET_ENTRY 2
#define RUST_REGULATOR_HANDLE_STAGE_PUT_ENTRY 3
#define RUST_REGULATOR_HANDLE_STAGE_BULK_GET_ENTRY 4
#define RUST_REGULATOR_HANDLE_STAGE_BULK_FREE_ENTRY 5
#define RUST_REGULATOR_HANDLE_STAGE_DEVM_GET_ENTRY 6
#define RUST_REGULATOR_HANDLE_STAGE_DEVM_EXCLUSIVE_ENTRY 7
#define RUST_REGULATOR_HANDLE_STAGE_DEVM_OPTIONAL_ENTRY 8
#define RUST_REGULATOR_HANDLE_STAGE_DEVM_PUT_ENTRY 9
#define RUST_REGULATOR_HANDLE_STAGE_DEVM_BULK_GET_ENTRY 10
#define RUST_REGULATOR_HANDLE_STAGE_DEVM_BULK_EXCLUSIVE_ENTRY 11
#define RUST_REGULATOR_HANDLE_STAGE_DEVM_BULK_CONST_ENTRY 12
#define RUST_REGULATOR_HANDLE_STAGE_DEVM_BULK_PUT_ENTRY 13
#define RUST_REGULATOR_HANDLE_STAGE_COMMON_CHECK_ENTRY 14
#define RUST_REGULATOR_HANDLE_STAGE_GET_INTERNAL_ENTRY 15
#define RUST_REGULATOR_HANDLE_STAGE_GET_COMMON_ENTRY 16
#define RUST_REGULATOR_HANDLE_STAGE_RESOLVE_SUPPLY 17
#define RUST_REGULATOR_HANDLE_STAGE_CREATE_ENTRY 18
#define RUST_REGULATOR_HANDLE_STAGE_NAME_ALLOC 19
#define RUST_REGULATOR_HANDLE_STAGE_HANDLE_ALLOC 20
#define RUST_REGULATOR_HANDLE_STAGE_LIST_PUBLISH 21
#define RUST_REGULATOR_HANDLE_STAGE_AUXILIARY_PUBLISH 22
#define RUST_REGULATOR_HANDLE_STAGE_EXCLUSIVE_INIT 23
#define RUST_REGULATOR_HANDLE_STAGE_SUPPLY_ENABLE 24
#define RUST_REGULATOR_HANDLE_STAGE_DEVICE_LINK_PUBLISH 25
#define RUST_REGULATOR_HANDLE_STAGE_PUT_INTERNAL_ENTRY 26
#define RUST_REGULATOR_HANDLE_STAGE_DESTROY_ENTRY 27
#define RUST_REGULATOR_HANDLE_STAGE_LIST_RETIRE 28
#define RUST_REGULATOR_HANDLE_STAGE_FINAL_REFERENCES 29
#define RUST_REGULATOR_HANDLE_STAGE_BULK_INTERNAL_ENTRY 30
#define RUST_REGULATOR_HANDLE_STAGE_BULK_ACQUIRE 31
#define RUST_REGULATOR_HANDLE_STAGE_BULK_LOAD 32
#define RUST_REGULATOR_HANDLE_STAGE_BULK_ROLLBACK 33
#define RUST_REGULATOR_HANDLE_STAGE_BULK_RELEASE 34
#define RUST_REGULATOR_HANDLE_STAGE_DEVM_SINGLE_INTERNAL 35
#define RUST_REGULATOR_HANDLE_STAGE_DEVM_BULK_INTERNAL 36
#define RUST_REGULATOR_HANDLE_STAGE_DEVM_PUBLISH 37
#define RUST_REGULATOR_HANDLE_STAGE_DEVM_RELEASE 38
#define RUST_REGULATOR_HANDLE_STAGE_CONST_COPY 39

#define RUST_REGULATOR_HANDLE_FAIL_MODULE_GET 0
#define RUST_REGULATOR_HANDLE_FAIL_NAME_ALLOC 1
#define RUST_REGULATOR_HANDLE_FAIL_HANDLE_ALLOC 2
#define RUST_REGULATOR_HANDLE_FAIL_EXCLUSIVE_SUPPLY 3
#define RUST_REGULATOR_HANDLE_FAIL_BULK_ACQUIRE 4
#define RUST_REGULATOR_HANDLE_FAIL_BULK_LOAD 5
#define RUST_REGULATOR_HANDLE_FAIL_MANAGED_PUBLISH 6
#define RUST_REGULATOR_HANDLE_FAIL_CONST_COPY 7

void rust_regulator_handle_test_reset(void);
unsigned int rust_regulator_handle_test_count(unsigned int stage);
unsigned int rust_regulator_handle_test_failure_count(void);
void rust_regulator_handle_test_fail_next(unsigned int failure);

#endif /* CONFIG_REGULATOR_HANDLE_STATE_KUNIT_TEST */

#endif /* _LINUX_REGULATOR_HANDLE_STATE_RUST_H */
