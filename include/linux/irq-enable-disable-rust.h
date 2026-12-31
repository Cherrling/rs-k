/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_IRQ_ENABLE_DISABLE_RUST_H
#define _LINUX_IRQ_ENABLE_DISABLE_RUST_H

#include <linux/types.h>

struct irq_desc;

#ifdef CONFIG_RUST_IRQ_ENABLE_DISABLE_STATE

void __disable_irq(struct irq_desc *desc);
void __enable_irq(struct irq_desc *desc);

struct irq_desc *
rust_helper_irq_ed_get_desc_buslock(unsigned int irq, unsigned long *flags,
				    unsigned int check);
void rust_helper_irq_ed_put_desc_busunlock(struct irq_desc *desc,
					   unsigned long flags);
int rust_helper_irq_ed_depth(struct irq_desc *desc);
void rust_helper_irq_ed_set_depth(struct irq_desc *desc, int depth);
bool rust_helper_irq_ed_suspended(struct irq_desc *desc);
bool rust_helper_irq_ed_noprobe(struct irq_desc *desc);
void rust_helper_irq_ed_set_noprobe(struct irq_desc *desc, bool noprobe);
bool rust_helper_irq_ed_chip_present(struct irq_desc *desc);
void rust_helper_irq_ed_might_sleep(void);
void rust_helper_irq_ed_disable(struct irq_desc *desc);
void rust_helper_irq_ed_startup(struct irq_desc *desc);
void rust_helper_irq_ed_synchronize_irq(unsigned int irq);
bool rust_helper_irq_ed_synchronize_hardirq(unsigned int irq);
void rust_helper_irq_ed_warn_unbalanced(struct irq_desc *desc);
void rust_helper_irq_ed_warn_no_chip(unsigned int irq);

#define RUST_IRQ_ENABLE_DISABLE_STATE_FAIL_DISABLE_AFTER_DEPTH_SET 0U
#define RUST_IRQ_ENABLE_DISABLE_STATE_FAIL_ENABLE_AFTER_NOPROBE 1U
#define RUST_IRQ_ENABLE_DISABLE_STATE_FAIL_ENABLE_AFTER_DEPTH_DECREMENT 2U
#define RUST_IRQ_ENABLE_DISABLE_STATE_FAIL_COUNT 3U
#define RUST_IRQ_ENABLE_DISABLE_STATE_CHECK_GLOBAL 1U
#define RUST_IRQ_ENABLE_DISABLE_STATE_IRQS_SUSPENDED 0x00000800U

#define RUST_IRQ_ENABLE_DISABLE_STATE_WARN_UNBALANCED 0U
#define RUST_IRQ_ENABLE_DISABLE_STATE_WARN_NO_CHIP 1U
#define RUST_IRQ_ENABLE_DISABLE_STATE_WARN_COUNT 2U

#define RUST_IRQ_ENABLE_DISABLE_STATE_EVENT_SYNC_IRQ 0U
#define RUST_IRQ_ENABLE_DISABLE_STATE_EVENT_SYNC_HARDIRQ 1U
#define RUST_IRQ_ENABLE_DISABLE_STATE_EVENT_COUNT 8U

#ifdef CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST

struct irq_enable_ctx {
	int depth;
	unsigned int istate;
	bool noprobe;
	bool desc_present;
	bool chip_present;
	unsigned int disable_calls;
	unsigned int startup_calls;
	unsigned int sync_calls;
	unsigned int hard_sync_calls;
	unsigned int might_sleep_calls;
	unsigned int warn_calls[RUST_IRQ_ENABLE_DISABLE_STATE_WARN_COUNT];
	unsigned int event_order[RUST_IRQ_ENABLE_DISABLE_STATE_EVENT_COUNT];
	unsigned int event_count;
	unsigned int failure_point;
	unsigned int failure_count;
};

void rust_irq_enable_test_reset(struct irq_enable_ctx *context, int depth,
				unsigned int istate, bool noprobe,
				bool desc_present, bool chip_present);
bool rust_irq_enable_test_disable_nosync(
	struct irq_enable_ctx *context);
bool rust_irq_enable_test_disable(struct irq_enable_ctx *context,
				  bool hardirq);
bool rust_irq_enable_test_enable(struct irq_enable_ctx *context);
void rust_irq_enable_test_nmi_nosync(struct irq_enable_ctx *context);
void rust_irq_enable_test_nmi(struct irq_enable_ctx *context);
void rust_irq_enable_test_locked_disable(struct irq_enable_ctx *context);
void rust_irq_enable_test_locked_enable(struct irq_enable_ctx *context);
void rust_irq_enable_test_fail_next(struct irq_enable_ctx *context,
				    unsigned int point);

#endif /* IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_IRQ_ENABLE_DISABLE_STATE */

#endif /* _LINUX_IRQ_ENABLE_DISABLE_RUST_H */
