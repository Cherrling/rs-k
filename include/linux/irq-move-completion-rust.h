/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_IRQ_MOVE_COMPLETION_RUST_H
#define _LINUX_IRQ_MOVE_COMPLETION_RUST_H

#include <linux/types.h>

struct irq_data;
struct irq_desc;

#ifdef CONFIG_RUST_IRQ_MOVE_COMPLETION_STATE

bool irq_fixup_move_pending(struct irq_desc *desc, bool force_clear);
void irq_force_complete_move(struct irq_desc *desc);

struct irq_desc *rust_helper_irq_mc_desc_from_data(struct irq_data *data);
struct irq_data *rust_helper_irq_mc_data_from_desc(struct irq_desc *desc);
struct irq_data *rust_helper_irq_mc_parent_data(struct irq_data *data);

bool rust_helper_irq_mc_setaffinity_pending(struct irq_data *data);
void rust_helper_irq_mc_set_move_pending(struct irq_data *data);
void rust_helper_irq_mc_clear_move_pending(struct irq_data *data);

bool rust_helper_irq_mc_irq_disabled(struct irq_data *data);
bool rust_helper_irq_mc_irq_masked(struct irq_data *data);
bool rust_helper_irq_mc_irq_per_cpu(struct irq_data *data);
bool rust_helper_irq_mc_can_move_pcntxt(struct irq_data *data);

bool rust_helper_irq_mc_chip_has_affinity(struct irq_data *data);
bool rust_helper_irq_mc_chip_has_force_complete(struct irq_data *data);

bool rust_helper_irq_mc_pending_mask_empty(struct irq_desc *desc);
bool rust_helper_irq_mc_pending_mask_intersects_online(struct irq_desc *desc);
void rust_helper_irq_mc_pending_mask_clear(struct irq_desc *desc);
int rust_helper_irq_mc_do_set_affinity_pending(struct irq_data *data,
					       struct irq_desc *desc);

void rust_helper_irq_mc_chip_mask(struct irq_data *data);
void rust_helper_irq_mc_chip_unmask(struct irq_data *data);
void rust_helper_irq_mc_chip_force_complete(struct irq_data *data);

void rust_helper_irq_mc_assert_irq_lock(struct irq_desc *desc);
void rust_helper_irq_mc_warn_percpu(void);

#define RUST_IRQ_MOVE_COMPLETION_STATE_EBUSY (-16)

#define RUST_IRQ_MOVE_COMPLETION_STATE_FAIL_FIXUP_AFTER_CLEAR 0U
#define RUST_IRQ_MOVE_COMPLETION_STATE_FAIL_MASKED_AFTER_CLEAR 1U
#define RUST_IRQ_MOVE_COMPLETION_STATE_FAIL_ACTIVE_AFTER_MASK 2U
#define RUST_IRQ_MOVE_COMPLETION_STATE_FAIL_COUNT 3U

#define RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_MASK 0U
#define RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_AFFINITY 1U
#define RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_CLEAR_MASK 2U
#define RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_UNMASK 3U
#define RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_FORCE_COMPLETE 4U
#define RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_COUNT 8U

#ifdef CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST

struct irq_move_ctx;

struct irq_move_test_node {
	struct irq_move_test_node *parent;
	struct irq_move_ctx *context;
	bool per_cpu;
	bool disabled;
	bool masked;
	bool can_move;
	bool chip_affinity;
	bool chip_force_complete;
	unsigned int affinity_calls;
	unsigned int mask_calls;
	unsigned int unmask_calls;
	unsigned int force_complete_calls;
};

struct irq_move_ctx {
	struct irq_move_test_node top;
	struct irq_move_test_node parent;
	struct irq_move_test_node grandparent;
	bool pending;
	bool pending_mask_empty;
	bool pending_mask_intersects_online;
	int affinity_result;
	unsigned int pending_set_calls;
	unsigned int pending_clear_calls;
	unsigned int pending_clear_mask_calls;
	unsigned int lock_checks;
	unsigned int per_cpu_warnings;
	unsigned int event_order[RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_COUNT];
	unsigned int event_count;
	unsigned int failure_point;
	unsigned int failure_count;
};

void rust_irq_move_test_reset(struct irq_move_ctx *context);
bool rust_irq_move_test_fixup(struct irq_move_ctx *context, bool force_clear);
bool rust_irq_move_test_masked(struct irq_move_ctx *context);
bool rust_irq_move_test_active(struct irq_move_ctx *context);
bool rust_irq_move_test_can_move(struct irq_move_ctx *context);
void rust_irq_move_test_force_complete(struct irq_move_ctx *context);
void rust_irq_move_test_fail_next(struct irq_move_ctx *context,
				  unsigned int point);

#endif /* IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST */

#endif /* RUST_IRQ_MOVE_COMPLETION_STATE */

#endif /* _LINUX_IRQ_MOVE_COMPLETION_RUST_H */
