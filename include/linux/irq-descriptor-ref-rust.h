/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_IRQ_DESCRIPTOR_REF_RUST_H
#define _LINUX_IRQ_DESCRIPTOR_REF_RUST_H

#include <linux/types.h>

struct irq_desc;
struct kobject;
struct rcu_head;

#ifdef CONFIG_SPARSE_IRQ

void irq_desc_ref_init(struct irq_desc *desc);
bool irq_desc_get_ref(struct irq_desc *desc);
void irq_desc_put_ref(struct irq_desc *desc);
void irq_desc_free_rcu(struct irq_desc *desc);
void delayed_free_desc(struct rcu_head *rhp);
void irq_kobj_release(struct kobject *kobj);

#ifdef CONFIG_RUST_IRQ_DESCRIPTOR_REF_STATE

struct irq_desc *
rust_helper_irq_descriptor_ref_state_desc_from_kobj(struct kobject *kobj);
struct irq_desc *
rust_helper_irq_descriptor_ref_state_desc_from_rcu(struct rcu_head *rhp);
unsigned int
rust_helper_irq_descriptor_ref_state_ref_init(struct irq_desc *desc);
bool rust_helper_irq_descriptor_ref_state_ref_get(struct irq_desc *desc);
bool rust_helper_irq_descriptor_ref_state_ref_put(struct irq_desc *desc);
void rust_helper_irq_descriptor_ref_state_schedule_free(struct irq_desc *desc);
void rust_helper_irq_descriptor_ref_state_kobject_put(struct irq_desc *desc);
void rust_helper_irq_descriptor_ref_state_free_masks(struct irq_desc *desc);
void rust_helper_irq_descriptor_ref_state_free_percpu(struct irq_desc *desc);
void rust_helper_irq_descriptor_ref_state_free_storage(struct irq_desc *desc);

#endif /* CONFIG_RUST_IRQ_DESCRIPTOR_REF_STATE */

#endif /* CONFIG_SPARSE_IRQ */

#if defined(CONFIG_RUST_IRQ_DESCRIPTOR_REF_STATE) && \
	defined(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)

#define RUST_IRQ_DESCRIPTOR_REF_STATE_NO_FAILURE UINT_MAX

#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_INIT_ENTRY 0U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_INIT_PUBLISH 1U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_INIT_ROLLBACK 2U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_INIT_COMPLETE 3U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_GET_ENTRY 4U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_GET_ACQUIRED 5U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_GET_FAILED 6U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_GET_ROLLBACK 7U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_GET_COMPLETE 8U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_PUT_ENTRY 9U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_PUT_NONFINAL 10U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_PUT_FINAL 11U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_PUT_ROLLBACK 12U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_PUT_COMPLETE 13U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RCU_ENTRY 14U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RCU_SCHEDULED 15U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RCU_COMPLETE 16U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_DELAYED_ENTRY 17U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_DELAYED_KOBJECT 18U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_DELAYED_COMPLETE 19U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RELEASE_ENTRY 20U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RELEASE_MASKS 21U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RELEASE_PCPU 22U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RELEASE_STORAGE 23U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RELEASE_COMPLETE 24U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_COUNT 25U

#define RUST_IRQ_DESCRIPTOR_REF_STATE_FAIL_INIT_AFTER_PUBLISH 0U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_FAIL_GET_AFTER_ACQUIRE 1U
#define RUST_IRQ_DESCRIPTOR_REF_STATE_FAIL_PUT_AFTER_RELEASE 2U

struct irq_descriptor_ref_state_test_context {
	unsigned int ref_count;
	unsigned int stage_counts[RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_COUNT];
	unsigned int failure_point;
	unsigned int failure_count;
	unsigned int free_order[3];
	unsigned int free_order_count;
};

void rust_irq_descriptor_ref_state_test_reset(
	struct irq_descriptor_ref_state_test_context *context,
	unsigned int initial_count);
void rust_irq_descriptor_ref_state_test_init(
	struct irq_descriptor_ref_state_test_context *context);
bool rust_irq_descriptor_ref_state_test_get(
	struct irq_descriptor_ref_state_test_context *context);
void rust_irq_descriptor_ref_state_test_put(
	struct irq_descriptor_ref_state_test_context *context);
void rust_irq_descriptor_ref_state_test_schedule(
	struct irq_descriptor_ref_state_test_context *context);
void rust_irq_descriptor_ref_state_test_delayed(
	struct irq_descriptor_ref_state_test_context *context);
void rust_irq_descriptor_ref_state_test_final(
	struct irq_descriptor_ref_state_test_context *context);

#endif /* Native IRQ descriptor reference state KUnit tests */

#endif /* _LINUX_IRQ_DESCRIPTOR_REF_RUST_H */
