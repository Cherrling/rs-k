/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_IRQ_AFFINITY_STATE_RUST_H
#define _LINUX_IRQ_AFFINITY_STATE_RUST_H

#include <linux/types.h>

struct cpumask;
struct irq_affinity_desc;
struct irq_affinity_notify;
struct irq_chip;
struct irq_data;
struct irq_desc;

#if defined(CONFIG_RUST_IRQ_AFFINITY_STATE) || \
	defined(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)
enum {
	RUST_IRQ_AFFINITY_ENTRY_CAN_SET = 1,
	RUST_IRQ_AFFINITY_ENTRY_CAN_SET_USR = 2,
	RUST_IRQ_AFFINITY_ENTRY_DO_SET = 3,
	RUST_IRQ_AFFINITY_ENTRY_SCHEDULE_NOTIFY = 4,
	RUST_IRQ_AFFINITY_ENTRY_SET_LOCKED = 5,
	RUST_IRQ_AFFINITY_ENTRY_UPDATE_DESC = 6,
	RUST_IRQ_AFFINITY_ENTRY_SET = 7,
	RUST_IRQ_AFFINITY_ENTRY_FORCE = 8,
	RUST_IRQ_AFFINITY_ENTRY_APPLY_HINT = 9,
	RUST_IRQ_AFFINITY_ENTRY_SET_NOTIFIER = 10,
	RUST_IRQ_AFFINITY_ENTRY_SETUP = 11,
	RUST_IRQ_AFFINITY_ENTRY_VCPU = 12,
	RUST_IRQ_AFFINITY_STAGE_ENTRY = 0,
	RUST_IRQ_AFFINITY_STAGE_PROGRESS = 1,
	RUST_IRQ_AFFINITY_STAGE_ROLLBACK = 2,
	RUST_IRQ_AFFINITY_STAGE_COMPLETE = 3,
};
#endif

#ifdef CONFIG_RUST_IRQ_AFFINITY_STATE

bool irq_can_set_affinity_usr(unsigned int irq);
int irq_do_set_affinity(struct irq_data *data, const struct cpumask *dest,
			bool force);
void irq_affinity_schedule_notify_work(struct irq_desc *desc);
int irq_setup_affinity(struct irq_desc *desc);

struct irq_desc *rust_helper_irq_affinity_state_desc(unsigned int irq);
struct irq_data *
rust_helper_irq_affinity_state_desc_data(struct irq_desc *desc);
struct irq_desc *
rust_helper_irq_affinity_state_data_desc(struct irq_data *data);
int rust_helper_irq_affinity_state_desc_node(struct irq_desc *desc);
struct irq_chip *
rust_helper_irq_affinity_state_data_chip(struct irq_data *data);
struct irq_data *
rust_helper_irq_affinity_state_data_parent(struct irq_data *data);
u32 rust_helper_irq_affinity_state_data_state(struct irq_data *data);
void rust_helper_irq_affinity_state_or_state(struct irq_data *data, u32 state);
void rust_helper_irq_affinity_state_clear_state(struct irq_data *data,
						u32 state);
bool rust_helper_irq_affinity_state_chip_has_affinity(
	const struct irq_chip *chip);
unsigned long
rust_helper_irq_affinity_state_chip_flags(const struct irq_chip *chip);
bool rust_helper_irq_affinity_state_chip_has_vcpu_affinity(
	const struct irq_chip *chip);
bool rust_helper_irq_affinity_state_desc_is_nmi(const struct irq_desc *desc);

const struct cpumask *
rust_helper_irq_affinity_state_data_affinity(const struct irq_data *data);
const struct cpumask *rust_helper_irq_affinity_state_data_effective_affinity(
	const struct irq_data *data);
void rust_helper_irq_affinity_state_copy_affinity(struct irq_data *data,
						  const struct cpumask *mask);
void rust_helper_irq_affinity_state_update_effective_affinity(
	struct irq_data *data, const struct cpumask *mask);
void rust_helper_irq_affinity_state_copy_pending(struct irq_desc *desc,
						 const struct cpumask *mask);
void rust_helper_irq_affinity_state_set_affinity_hint(
	struct irq_desc *desc, const struct cpumask *mask);

const struct cpumask *rust_helper_irq_affinity_state_cpu_online_mask(void);
const struct cpumask *rust_helper_irq_affinity_state_default_affinity(void);
bool rust_helper_irq_affinity_state_managed_housekeeping_enabled(void);
const struct cpumask *
rust_helper_irq_affinity_state_managed_housekeeping_mask(void);
struct cpumask *rust_helper_irq_affinity_state_tmp_mask(void);
bool rust_helper_irq_affinity_state_cpumask_empty(const struct cpumask *mask);
bool rust_helper_irq_affinity_state_cpumask_intersects(
	const struct cpumask *left, const struct cpumask *right);
void rust_helper_irq_affinity_state_cpumask_and(struct cpumask *dest,
						const struct cpumask *left,
						const struct cpumask *right);
void rust_helper_irq_affinity_state_cpumask_copy(struct cpumask *dest,
						 const struct cpumask *source);
const struct cpumask *rust_helper_irq_affinity_state_node_mask(int node);
void rust_helper_irq_affinity_state_setup_mask_lock(void);
void rust_helper_irq_affinity_state_setup_mask_unlock(void);
struct cpumask *rust_helper_irq_affinity_state_setup_mask(void);

int rust_helper_irq_affinity_state_chip_set_affinity(struct irq_data *data,
						     const struct cpumask *mask,
						     bool force);
int rust_helper_irq_affinity_state_chip_set_vcpu_affinity(struct irq_data *data,
							  void *vcpu_info);
void rust_helper_irq_affinity_state_notify_threads(struct irq_desc *desc);
void rust_helper_irq_affinity_state_warn_empty_effective(
	const struct irq_data *data);
void rust_helper_irq_affinity_state_assert_desc_locked(
	const struct irq_desc *desc);
void rust_helper_irq_affinity_state_might_sleep(void);
void rust_helper_irq_affinity_state_domain_deactivate(struct irq_data *data);
int rust_helper_irq_affinity_state_domain_activate(struct irq_data *data,
						   bool reserve);

struct irq_desc *rust_helper_irq_affinity_state_get_desc_lock(
	unsigned int irq, unsigned long *flags, bool bus, unsigned int check);
void rust_helper_irq_affinity_state_put_desc_unlock(struct irq_desc *desc,
						    unsigned long flags,
						    bool bus);
void rust_helper_irq_affinity_state_lock_desc_irqsave(struct irq_desc *desc,
						      unsigned long *flags);
void rust_helper_irq_affinity_state_unlock_desc_irqrestore(
	struct irq_desc *desc, unsigned long flags);
void rust_helper_irq_affinity_state_lock_desc_irq(struct irq_desc *desc);
void rust_helper_irq_affinity_state_unlock_desc_irq(struct irq_desc *desc);

struct irq_affinity_notify *
rust_helper_irq_affinity_state_desc_notify(struct irq_desc *desc);
void rust_helper_irq_affinity_state_set_desc_notify(
	struct irq_desc *desc, struct irq_affinity_notify *notify);
void rust_helper_irq_affinity_state_notify_set_irq(
	struct irq_affinity_notify *notify, unsigned int irq);
void rust_helper_irq_affinity_state_notify_init_kref(
	struct irq_affinity_notify *notify);
void rust_helper_irq_affinity_state_notify_init_work(
	struct irq_affinity_notify *notify);
void rust_helper_irq_affinity_state_notify_get(
	struct irq_affinity_notify *notify);
bool rust_helper_irq_affinity_state_notify_schedule(
	struct irq_affinity_notify *notify);
void rust_helper_irq_affinity_state_notify_put(
	struct irq_affinity_notify *notify);
bool rust_helper_irq_affinity_state_notify_cancel_sync(
	struct irq_affinity_notify *notify);

const struct cpumask *rust_helper_irq_affinity_state_desc_affinity_mask(
	const struct irq_affinity_desc *affinity);
bool rust_helper_irq_affinity_state_desc_affinity_managed(
	const struct irq_affinity_desc *affinity);

#ifdef CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST
void rust_irq_affinity_state_test_reset(void);
void rust_irq_affinity_state_test_fail_next(u32 entry);
void rust_irq_affinity_state_test_fail_stage(u32 entry, u32 stage);
u32 rust_irq_affinity_state_test_failures(void);
u32 rust_irq_affinity_state_test_count(u32 entry, u32 stage);
bool rust_irq_affinity_state_test_state_clear(void);
bool rust_irq_affinity_state_test_observe_all(void);
#endif /* CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_IRQ_AFFINITY_STATE */

#ifdef CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST
bool irq_affinity_state_test_active_irq(unsigned int irq);
bool irq_affinity_state_test_active_desc(const struct irq_desc *desc);
bool irq_affinity_state_test_active_data(const struct irq_data *data);
#endif

#endif /* _LINUX_IRQ_AFFINITY_STATE_RUST_H */
