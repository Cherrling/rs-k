/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_PHY_PROVIDER_REGISTRY_STATE_RUST_H
#define _LINUX_PHY_PROVIDER_REGISTRY_STATE_RUST_H

#include <linux/phy/phy.h>

struct phy_provider *of_phy_provider_lookup(struct device_node *node);

#ifdef CONFIG_RUST_PHY_PROVIDER_REGISTRY_STATE

void rust_helper_phy_provider_registry_lock(void);
void rust_helper_phy_provider_registry_unlock(void);
void rust_helper_phy_provider_registry_assert_lock_held(void);
struct phy_provider *rust_helper_phy_provider_registry_list_first(void);
struct phy_provider *
rust_helper_phy_provider_registry_list_next(struct phy_provider *provider);
void rust_helper_phy_provider_registry_list_add_tail(
	struct phy_provider *provider);
void rust_helper_phy_provider_registry_list_del(struct phy_provider *provider);
void *rust_helper_phy_provider_registry_alloc(size_t size);
void rust_helper_phy_provider_registry_free(void *ptr);
struct device_node *
rust_helper_phy_provider_registry_node_get(struct device_node *node);
struct device_node *
rust_helper_phy_provider_registry_node_parent(struct device_node *node);
void rust_helper_phy_provider_registry_node_put(struct device_node *node);
struct device_node *
rust_helper_phy_provider_registry_node_child_next(struct device_node *parent,
						  struct device_node *prev);
struct device_node *
rust_helper_phy_provider_registry_device_node(struct device *dev);
struct device_node *rust_helper_phy_provider_registry_provider_children(
	struct phy_provider *provider);
bool rust_helper_phy_provider_registry_device_matches(
	struct phy_provider *provider, struct device_node *node);
bool rust_helper_phy_provider_registry_ptr_is_err(struct phy_provider *provider);
struct phy_provider *rust_helper_phy_provider_registry_err_ptr(int error);
bool rust_helper_phy_provider_registry_warn_missing_device(struct device *dev);
void *rust_helper_phy_provider_registry_devres_alloc(void);
void rust_helper_phy_provider_registry_devres_set(
	void *res, struct phy_provider *provider);
void rust_helper_phy_provider_registry_devres_add(struct device *dev,
						  void *res);
void rust_helper_phy_provider_registry_devres_free(void *res);
int rust_helper_phy_provider_registry_devres_release(
	struct device *dev, struct phy_provider *provider);
void rust_helper_phy_provider_registry_warn_missing_devres(struct device *dev,
							   int result);

#endif /* CONFIG_RUST_PHY_PROVIDER_REGISTRY_STATE */

#ifdef CONFIG_PHY_PROVIDER_REGISTRY_STATE_KUNIT_TEST

#define RUST_PHY_PROVIDER_STAGE_LOOKUP_ENTRY 0
#define RUST_PHY_PROVIDER_STAGE_LOOKUP_LIST_MATCH 1
#define RUST_PHY_PROVIDER_STAGE_LOOKUP_CHILD_VISIT 2
#define RUST_PHY_PROVIDER_STAGE_LOOKUP_CHILD_MATCH 3
#define RUST_PHY_PROVIDER_STAGE_LOOKUP_MISS 4
#define RUST_PHY_PROVIDER_STAGE_REGISTER_ENTRY 5
#define RUST_PHY_PROVIDER_STAGE_REGISTER_ANCESTRY 6
#define RUST_PHY_PROVIDER_STAGE_REGISTER_ALLOC 7
#define RUST_PHY_PROVIDER_STAGE_REGISTER_LINK 8
#define RUST_PHY_PROVIDER_STAGE_REGISTER_PUBLISHED 9
#define RUST_PHY_PROVIDER_STAGE_DEVM_ENTRY 10
#define RUST_PHY_PROVIDER_STAGE_DEVM_ALLOC 11
#define RUST_PHY_PROVIDER_STAGE_DEVM_BUILT 12
#define RUST_PHY_PROVIDER_STAGE_DEVM_PUBLISHED 13
#define RUST_PHY_PROVIDER_STAGE_UNREGISTER_ENTRY 14
#define RUST_PHY_PROVIDER_STAGE_UNREGISTER_LINK 15
#define RUST_PHY_PROVIDER_STAGE_UNREGISTER_FINAL 16
#define RUST_PHY_PROVIDER_STAGE_DEVM_UNREGISTER_ENTRY 17
#define RUST_PHY_PROVIDER_STAGE_DEVM_RELEASE 18
#define RUST_PHY_PROVIDER_STAGE_DEVM_RESULT 19

#define RUST_PHY_PROVIDER_FAIL_REGISTER_ALLOC 0
#define RUST_PHY_PROVIDER_FAIL_DEVM_ALLOC 1
#define RUST_PHY_PROVIDER_FAIL_DEVM_PUBLISH 2

struct phy_provider *
phy_provider_registry_test_lookup(struct device_node *node);

#ifdef CONFIG_RUST_PHY_PROVIDER_REGISTRY_STATE
void rust_phy_provider_registry_test_reset(void);
u32 rust_phy_provider_registry_test_count(u32 stage);
u32 rust_phy_provider_registry_test_failure_count(void);
void rust_phy_provider_registry_test_fail_next(u32 failure);
#endif /* CONFIG_RUST_PHY_PROVIDER_REGISTRY_STATE */

#endif /* CONFIG_PHY_PROVIDER_REGISTRY_STATE_KUNIT_TEST */

#endif /* _LINUX_PHY_PROVIDER_REGISTRY_STATE_RUST_H */
