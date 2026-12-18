/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_IRQ_DOMAIN_STATE_RUST_H
#define _LINUX_IRQ_DOMAIN_STATE_RUST_H

#include <linux/types.h>

struct device;
struct fwnode_handle;
struct irq_domain;
struct irq_domain_chip_generic_info;
struct irq_domain_info;
struct irq_domain_ops;
struct irq_fwspec;

#if defined(CONFIG_RUST_IRQ_DOMAIN_STATE) || \
	defined(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)
enum {
	RUST_IRQ_DOMAIN_ENTRY_INSTANTIATE = 1,
	RUST_IRQ_DOMAIN_ENTRY_REMOVE = 2,
	RUST_IRQ_DOMAIN_ENTRY_UPDATE = 3,
	RUST_IRQ_DOMAIN_ENTRY_CREATE_SIMPLE = 4,
	RUST_IRQ_DOMAIN_ENTRY_CREATE_LEGACY = 5,
	RUST_IRQ_DOMAIN_ENTRY_FIND = 6,
	RUST_IRQ_DOMAIN_ENTRY_SET_DEFAULT = 7,
	RUST_IRQ_DOMAIN_ENTRY_GET_DEFAULT = 8,
	RUST_IRQ_DOMAIN_STAGE_ENTRY = 0,
	RUST_IRQ_DOMAIN_STAGE_PROGRESS = 1,
	RUST_IRQ_DOMAIN_STAGE_ROLLBACK = 2,
	RUST_IRQ_DOMAIN_STAGE_COMPLETE = 3,
};
#endif

#ifdef CONFIG_RUST_IRQ_DOMAIN_STATE

struct fwnode_handle *
rust_helper_irq_domain_state_info_fwnode(const struct irq_domain_info *info);
unsigned int rust_helper_irq_domain_state_info_domain_flags(
	const struct irq_domain_info *info);
unsigned int
rust_helper_irq_domain_state_info_size(const struct irq_domain_info *info);
unsigned long
rust_helper_irq_domain_state_info_hwirq_max(const struct irq_domain_info *info);
int rust_helper_irq_domain_state_info_direct_max(
	const struct irq_domain_info *info);
unsigned int rust_helper_irq_domain_state_info_hwirq_base(
	const struct irq_domain_info *info);
unsigned int
rust_helper_irq_domain_state_info_virq_base(const struct irq_domain_info *info);
unsigned int
rust_helper_irq_domain_state_info_bus_token(const struct irq_domain_info *info);
const struct irq_domain_ops *
rust_helper_irq_domain_state_info_ops(const struct irq_domain_info *info);
void *
rust_helper_irq_domain_state_info_host_data(const struct irq_domain_info *info);
struct device *
rust_helper_irq_domain_state_info_dev(const struct irq_domain_info *info);
struct irq_domain *
rust_helper_irq_domain_state_info_parent(const struct irq_domain_info *info);
struct irq_domain_chip_generic_info *
rust_helper_irq_domain_state_info_dgc_info(const struct irq_domain_info *info);
int rust_helper_irq_domain_state_call_initializer(
	const struct irq_domain_info *info, struct irq_domain *domain);

struct irq_domain *
rust_helper_irq_domain_state_alloc_domain(const struct irq_domain_info *info);
int rust_helper_irq_domain_state_resolve_name(
	struct irq_domain *domain, const struct irq_domain_info *info);

struct fwnode_handle *
rust_helper_irq_domain_state_fwnode_get(struct fwnode_handle *fwnode);
void rust_helper_irq_domain_state_mark_fwnode(struct fwnode_handle *fwnode,
					      bool initialized);
void rust_helper_irq_domain_state_put_fwnode(struct fwnode_handle *fwnode);

void rust_helper_irq_domain_state_set_fwnode(struct irq_domain *domain,
					     struct fwnode_handle *fwnode);
void rust_helper_irq_domain_state_set_ops(struct irq_domain *domain,
					  const struct irq_domain_ops *ops);
void rust_helper_irq_domain_state_set_host_data(struct irq_domain *domain,
						void *host_data);
void rust_helper_irq_domain_state_set_bus_token(struct irq_domain *domain,
						unsigned int bus_token);
void rust_helper_irq_domain_state_set_hwirq_max(struct irq_domain *domain,
						unsigned long hwirq_max);
void rust_helper_irq_domain_state_set_revmap_size(struct irq_domain *domain,
						  unsigned int revmap_size);
void rust_helper_irq_domain_state_or_flags(struct irq_domain *domain,
					   unsigned int flags);
void rust_helper_irq_domain_state_set_exit(struct irq_domain *domain,
					   const struct irq_domain_info *info);
void rust_helper_irq_domain_state_set_dev(struct irq_domain *domain,
					  const struct irq_domain_info *info);
void rust_helper_irq_domain_state_set_parent(struct irq_domain *domain,
					     struct irq_domain *parent);
void rust_helper_irq_domain_state_init_mutex(struct irq_domain *domain);
void rust_helper_irq_domain_state_init_revmap(struct irq_domain *domain);
void rust_helper_irq_domain_state_check_hierarchy(struct irq_domain *domain);

int rust_helper_irq_domain_state_alloc_generic_chips(
	struct irq_domain *domain, const struct irq_domain_info *info);
void rust_helper_irq_domain_state_remove_generic_chips(
	struct irq_domain *domain);
bool rust_helper_irq_domain_state_has_destroy_gc(
	const struct irq_domain *domain);

void rust_helper_irq_domain_state_lock(void);
void rust_helper_irq_domain_state_unlock(void);
void rust_helper_irq_domain_state_debugfs_add(struct irq_domain *domain);
void rust_helper_irq_domain_state_debugfs_remove(struct irq_domain *domain);
void rust_helper_irq_domain_state_list_add(struct irq_domain *domain);
void rust_helper_irq_domain_state_list_del(struct irq_domain *domain);
void rust_helper_irq_domain_state_warn_radix_nonempty(struct irq_domain *domain);
void rust_helper_irq_domain_state_log_added(struct irq_domain *domain);
void rust_helper_irq_domain_state_log_removed(struct irq_domain *domain);
int rust_helper_irq_domain_state_instantiate_descs(
	const struct irq_domain_info *info);
void rust_helper_irq_domain_state_associate_range(struct irq_domain *domain,
						  unsigned int irq_base,
						  unsigned long hwirq_base,
						  int count);

const char *
rust_helper_irq_domain_state_domain_name(const struct irq_domain *domain);
unsigned int
rust_helper_irq_domain_state_domain_bus_token(const struct irq_domain *domain);
struct fwnode_handle *
rust_helper_irq_domain_state_domain_fwnode(const struct irq_domain *domain);
bool rust_helper_irq_domain_state_name_allocated(
	const struct irq_domain *domain);
void rust_helper_irq_domain_state_set_name_allocated(struct irq_domain *domain);
void rust_helper_irq_domain_state_set_name(struct irq_domain *domain,
					   char *name);
void rust_helper_irq_domain_state_free_name(char *name);
void rust_helper_irq_domain_state_free_domain(struct irq_domain *domain);
char *
rust_helper_irq_domain_state_format_bus_name(const struct irq_domain *domain,
					     unsigned int bus_token);

struct irq_domain *rust_helper_irq_domain_state_get_default_domain(void);
void rust_helper_irq_domain_state_set_default_domain(struct irq_domain *domain);
void rust_helper_irq_domain_state_log_default_domain(struct irq_domain *domain);
bool rust_helper_irq_domain_state_default_is(struct irq_domain *domain);
bool rust_helper_irq_domain_state_has_exit(const struct irq_domain *domain);
void rust_helper_irq_domain_state_call_exit(struct irq_domain *domain);

struct irq_domain *rust_helper_irq_domain_state_first_domain(void);
struct irq_domain *
rust_helper_irq_domain_state_next_domain(struct irq_domain *domain);
bool rust_helper_irq_domain_state_has_select(const struct irq_domain *domain);
bool rust_helper_irq_domain_state_has_match(const struct irq_domain *domain);
int rust_helper_irq_domain_state_call_select(struct irq_domain *domain,
					     struct irq_fwspec *fwspec,
					     unsigned int bus_token);
int rust_helper_irq_domain_state_call_match(struct irq_domain *domain,
					    const struct irq_fwspec *fwspec,
					    unsigned int bus_token);
struct fwnode_handle *
rust_helper_irq_domain_state_fwspec_fwnode(const struct irq_fwspec *fwspec);
bool rust_helper_irq_domain_state_same_fwnode(
	const struct fwnode_handle *left, const struct fwnode_handle *right);

void rust_helper_irq_domain_state_init_simple_info(
	struct irq_domain_info *info, struct fwnode_handle *fwnode,
	unsigned int size, unsigned int first_irq,
	const struct irq_domain_ops *ops, void *host_data);
void rust_helper_irq_domain_state_init_legacy_info(
	struct irq_domain_info *info, struct fwnode_handle *fwnode,
	unsigned int size, unsigned int first_irq, unsigned long first_hwirq,
	const struct irq_domain_ops *ops, void *host_data);

bool rust_helper_irq_domain_state_warn_invalid_info(
	const struct irq_domain_info *info);

#ifdef CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST
void rust_irq_domain_state_test_reset(void);
void rust_irq_domain_state_test_fail_next(u32 entry);
void rust_irq_domain_state_test_fail_stage(u32 entry, u32 stage);
u32 rust_irq_domain_state_test_failures(void);
u32 rust_irq_domain_state_test_count(u32 entry, u32 stage);
bool rust_irq_domain_state_test_state_clear(void);
bool rust_irq_domain_state_test_observe_all(void);
#endif /* CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_IRQ_DOMAIN_STATE */

#ifdef CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST
bool irq_domain_state_test_active_domain(const struct irq_domain *domain);
bool irq_domain_state_test_active_fwnode(const struct fwnode_handle *fwnode);
bool irq_domain_state_test_active_fwspec(const struct irq_fwspec *fwspec);
bool irq_domain_state_test_active_info(const struct irq_domain_info *info);
#endif

#endif /* _LINUX_IRQ_DOMAIN_STATE_RUST_H */
