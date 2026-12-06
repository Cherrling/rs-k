/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for the native Rust devres resource-list state.
 */

#ifndef _LINUX_DEVRES_RESOURCE_STATE_RUST_H
#define _LINUX_DEVRES_RESOURCE_STATE_RUST_H

#include <linux/types.h>

struct device;
struct devres_node;

#ifdef CONFIG_RUST_DEVRES_RESOURCE_STATE

#define RUST_DEVRES_RESOURCE_STATE_TEST_FAIL_REMOVE_MATCH 1

void rust_devres_lock_irqsave(struct device *dev, unsigned long *flags);
void rust_devres_unlock_irqrestore(struct device *dev, unsigned long flags);
bool rust_devres_node_is_empty(const struct devres_node *node);
void rust_devres_node_require_empty(const struct devres_node *node);
void rust_devres_node_add_tail(struct device *dev, struct devres_node *node);
void rust_devres_node_del_init(struct devres_node *node);
void rust_devres_node_log_add(struct device *dev, struct devres_node *node);
void rust_devres_node_log_remove(struct device *dev, struct devres_node *node);

#ifdef CONFIG_KUNIT
void rust_devres_resource_state_test_reset(void);
void rust_devres_resource_state_test_fail_next(unsigned int stage);
unsigned int rust_devres_resource_state_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_DEVRES_RESOURCE_STATE */

#endif /* _LINUX_DEVRES_RESOURCE_STATE_RUST_H */
