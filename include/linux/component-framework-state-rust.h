/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_COMPONENT_FRAMEWORK_STATE_RUST_H
#define _LINUX_COMPONENT_FRAMEWORK_STATE_RUST_H

#include <linux/component.h>
#include <linux/device.h>
#include <linux/list.h>
#include <linux/types.h>

struct component;

struct component_match_array {
	void *data;
	int (*compare)(struct device *dev, void *data);
	int (*compare_typed)(struct device *dev, int subcomponent, void *data);
	void (*release)(struct device *dev, void *data);
	struct component *component;
	bool duplicate;
};

struct component_match {
	size_t alloc;
	size_t num;
	struct component_match_array *compare;
};

struct aggregate_device {
	struct list_head node;
	bool bound;

	const struct component_master_ops *ops;
	struct device *parent;
	struct component_match *match;
};

struct component {
	struct list_head node;
	struct aggregate_device *adev;
	bool bound;

	const struct component_ops *ops;
	int subcomponent;
	struct device *dev;
};

#ifdef CONFIG_RUST_COMPONENT_FRAMEWORK_STATE
struct component_match *rust_helper_component_framework_match_alloc(
	void (*release)(struct device *, void *));
bool rust_helper_component_framework_match_is_error(
	struct component_match **matchptr);
void rust_helper_component_framework_match_set_error(
	struct component_match **matchptr, long error);
int rust_helper_component_framework_match_resize(struct component_match *match,
						 size_t num);
void rust_helper_component_framework_match_free_compare(
	struct component_match *match);
void rust_helper_component_framework_match_devres_add(
	struct device *parent, struct component_match *match);

struct aggregate_device *rust_helper_component_framework_aggregate_alloc(void);
void rust_helper_component_framework_aggregate_free(
	struct aggregate_device *adev);
struct component *rust_helper_component_framework_component_alloc(void);
void rust_helper_component_framework_component_free(struct component *component);

void rust_helper_component_framework_aggregate_list_add(
	struct aggregate_device *adev);
void rust_helper_component_framework_aggregate_list_del(
	struct aggregate_device *adev);
struct aggregate_device *rust_helper_component_framework_aggregate_first(void);
struct aggregate_device *
rust_helper_component_framework_aggregate_next(struct aggregate_device *adev);

void rust_helper_component_framework_component_list_add_tail(
	struct component *component);
void rust_helper_component_framework_component_list_del(
	struct component *component);
struct component *rust_helper_component_framework_component_first(void);
struct component *
rust_helper_component_framework_component_next(struct component *component);

void rust_helper_component_framework_mutex_lock(void);
void rust_helper_component_framework_mutex_unlock(void);
bool rust_helper_component_framework_mutex_is_locked(void);
void rust_helper_component_framework_warn(bool condition);

bool rust_helper_component_framework_devres_open_group(struct device *dev,
						       void *id);
void rust_helper_component_framework_devres_close_group(struct device *dev,
							void *id);
void rust_helper_component_framework_devres_remove_group(struct device *dev,
							 void *id);
void rust_helper_component_framework_devres_release_group(struct device *dev,
							  void *id);

void rust_helper_component_framework_debugfs_add(struct aggregate_device *adev);
void rust_helper_component_framework_debugfs_del(struct aggregate_device *adev);

int rust_helper_component_framework_master_bind(struct aggregate_device *adev);
void rust_helper_component_framework_master_unbind(
	struct aggregate_device *adev);
int rust_helper_component_framework_component_bind(
	struct component *component, struct aggregate_device *adev, void *data);
void rust_helper_component_framework_component_unbind(
	struct component *component, struct aggregate_device *adev, void *data);

int rust_helper_component_framework_match_compare_simple(
	struct component_match *match, size_t index, struct device *dev);
int rust_helper_component_framework_match_compare_typed(
	struct component_match *match, size_t index, struct device *dev,
	int subcomponent);
void rust_helper_component_framework_match_release(
	struct component_match *match, size_t index, struct device *parent);

int rust_helper_component_framework_device_match_of_node(struct device *dev,
							 void *data);
void rust_helper_component_framework_of_node_put(void *data);
int rust_helper_component_framework_device_match_name(struct device *dev,
						      void *name);

void rust_helper_component_framework_log_adding(
	struct device *dev, const struct component_ops *ops);
void rust_helper_component_framework_log_master_try(struct device *parent);
void rust_helper_component_framework_log_master_lookup(struct device *parent,
						       size_t index);
void rust_helper_component_framework_log_master_found(
	struct device *parent, struct component *component);
void rust_helper_component_framework_log_master_incomplete(
	struct device *parent);
void rust_helper_component_framework_log_master_mismatch(
	struct device *parent, struct device *component);
void rust_helper_component_framework_log_master_bind_failed(
	struct device *parent, int ret);
void rust_helper_component_framework_log_component_binding(
	struct device *parent, struct component *component);
void rust_helper_component_framework_log_component_bound(
	struct device *parent, struct component *component);
void rust_helper_component_framework_log_component_bind_failed(
	struct device *parent, struct component *component, int ret);
void rust_helper_component_framework_log_component_unbinding(
	struct device *parent, struct component *component);
#endif

#ifdef CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST

#define RUST_COMPONENT_FRAMEWORK_TEST_MATCH_ALLOC 0
#define RUST_COMPONENT_FRAMEWORK_TEST_MATCH_RESIZE 1
#define RUST_COMPONENT_FRAMEWORK_TEST_MATCH_ENTRY 2
#define RUST_COMPONENT_FRAMEWORK_TEST_AGGREGATE_ALLOC 3
#define RUST_COMPONENT_FRAMEWORK_TEST_AGGREGATE_PUBLISH 4
#define RUST_COMPONENT_FRAMEWORK_TEST_MASTER_SEARCH 5
#define RUST_COMPONENT_FRAMEWORK_TEST_MASTER_GROUP 6
#define RUST_COMPONENT_FRAMEWORK_TEST_MASTER_BIND 7
#define RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_ALLOC 8
#define RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_ADD 9
#define RUST_COMPONENT_FRAMEWORK_TEST_MASTER_TRY 10
#define RUST_COMPONENT_FRAMEWORK_TEST_PARENT_GROUP 11
#define RUST_COMPONENT_FRAMEWORK_TEST_DEVICE_GROUP 12
#define RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_BIND 13
#define RUST_COMPONENT_FRAMEWORK_TEST_MASTER_UNBIND 14
#define RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_UNBIND 15
#define RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_REMOVE 16
#define RUST_COMPONENT_FRAMEWORK_TEST_COMPONENT_FREE 17

void rust_component_framework_state_test_reset(void);
void rust_component_framework_state_test_capture(bool enable);
unsigned int rust_component_framework_state_test_count(unsigned int stage);
unsigned int rust_component_framework_state_test_failure_count(void);
void rust_component_framework_state_test_fail_next(unsigned int stage);
unsigned int rust_component_framework_state_test_trace_count(void);
unsigned int rust_component_framework_state_test_trace_at(unsigned int index);

#endif /* CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST */

#endif /* _LINUX_COMPONENT_FRAMEWORK_STATE_RUST_H */
