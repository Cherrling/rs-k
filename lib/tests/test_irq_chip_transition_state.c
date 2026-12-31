// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/cleanup.h>
#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/cpumask.h>
#include <linux/irq.h>
#include <linux/irqdomain.h>
#include <linux/kthread.h>
#include <linux/slab.h>
#include <linux/smp.h>

#include <linux/irq-chip-transition-rust.h>

#include "../../kernel/irq/internals.h"

#define IRQ_CHIP_TRANSITION_TEST_WORKERS 4
#define IRQ_CHIP_TRANSITION_TEST_ITERATIONS 64
#define IRQ_CHIP_TRANSITION_TEST_TIMEOUT (10 * HZ)

#define IRQ_CHIP_TRANSITION_TEST_CALLBACK(kind) (1U << (kind))

struct irq_chip_transition_public_context {
	unsigned int startup;
	unsigned int shutdown;
	unsigned int enable;
	unsigned int disable;
	unsigned int mask;
	unsigned int unmask;
	unsigned int mask_ack;
	unsigned int ack;
	unsigned int eoi;
};

static struct irq_chip_transition_public_context *
irq_chip_transition_public_data(struct irq_data *data)
{
	return irq_data_get_irq_chip_data(data);
}

static unsigned int irq_chip_transition_public_startup(struct irq_data *data)
{
	irq_chip_transition_public_data(data)->startup++;
	return 0;
}

static void irq_chip_transition_public_shutdown(struct irq_data *data)
{
	irq_chip_transition_public_data(data)->shutdown++;
}

static void irq_chip_transition_public_enable(struct irq_data *data)
{
	irq_chip_transition_public_data(data)->enable++;
}

static void irq_chip_transition_public_disable(struct irq_data *data)
{
	irq_chip_transition_public_data(data)->disable++;
}

static void irq_chip_transition_public_mask(struct irq_data *data)
{
	irq_chip_transition_public_data(data)->mask++;
}

static void irq_chip_transition_public_unmask(struct irq_data *data)
{
	irq_chip_transition_public_data(data)->unmask++;
}

static void irq_chip_transition_public_mask_ack(struct irq_data *data)
{
	irq_chip_transition_public_data(data)->mask_ack++;
}

static void irq_chip_transition_public_ack(struct irq_data *data)
{
	irq_chip_transition_public_data(data)->ack++;
}

static void irq_chip_transition_public_eoi(struct irq_data *data)
{
	irq_chip_transition_public_data(data)->eoi++;
}

static int irq_chip_transition_public_affinity(struct irq_data *data,
					       const struct cpumask *dest,
					       bool force)
{
	irq_data_update_effective_affinity(data, dest);
	return IRQ_SET_MASK_OK_DONE;
}

static struct irq_chip irq_chip_transition_public_chip = {
	.name = "irq-chip-transition-test",
	.irq_startup = irq_chip_transition_public_startup,
	.irq_shutdown = irq_chip_transition_public_shutdown,
	.irq_enable = irq_chip_transition_public_enable,
	.irq_disable = irq_chip_transition_public_disable,
	.irq_mask = irq_chip_transition_public_mask,
	.irq_unmask = irq_chip_transition_public_unmask,
	.irq_mask_ack = irq_chip_transition_public_mask_ack,
	.irq_ack = irq_chip_transition_public_ack,
	.irq_eoi = irq_chip_transition_public_eoi,
	.irq_set_affinity = irq_chip_transition_public_affinity,
	.flags = IRQCHIP_EOI_THREADED | IRQCHIP_SKIP_SET_WAKE,
};

static void irq_chip_trans_test_public_lifecycle(struct kunit *test)
{
	struct irq_chip_transition_public_context calls = {};
	struct irq_desc *desc;
	struct irq_data *data;
	int virq;

	virq = irq_domain_alloc_descs(-1, 1, 0, NUMA_NO_NODE, NULL);
	KUNIT_ASSERT_GE(test, virq, 0);

	desc = irq_to_desc(virq);
	KUNIT_ASSERT_PTR_NE(test, desc, NULL);
	desc->percpu_enabled = kzalloc_obj(*desc->percpu_enabled, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, desc->percpu_enabled);

	KUNIT_ASSERT_EQ(test, 0,
			irq_set_chip(virq, &irq_chip_transition_public_chip));
	KUNIT_ASSERT_EQ(test, 0, irq_set_chip_data(virq, &calls));
	KUNIT_ASSERT_EQ(test, 0, irq_set_handler_data(virq, &calls));

	scoped_guard(raw_spinlock_irqsave, &desc->lock) {
		data = irq_desc_get_irq_data(desc);

		KUNIT_EXPECT_EQ(test, 0, irq_activate(desc));
		KUNIT_EXPECT_TRUE(test, irqd_is_activated(data));
		KUNIT_EXPECT_EQ(test, 0, irq_startup(desc, false, true));
		KUNIT_EXPECT_TRUE(test, irqd_is_started(data));
		KUNIT_EXPECT_FALSE(test, irqd_irq_disabled(data));
		KUNIT_EXPECT_FALSE(test, irqd_irq_masked(data));

		mask_irq(desc);
		KUNIT_EXPECT_TRUE(test, irqd_irq_masked(data));
		unmask_irq(desc);
		KUNIT_EXPECT_FALSE(test, irqd_irq_masked(data));
		mask_ack_irq(desc);
		KUNIT_EXPECT_TRUE(test, irqd_irq_masked(data));
		unmask_threaded_irq(desc);
		KUNIT_EXPECT_FALSE(test, irqd_irq_masked(data));

		irq_percpu_enable(desc, 0);
		KUNIT_EXPECT_TRUE(test,
				  cpumask_test_cpu(0, desc->percpu_enabled));
		irq_percpu_disable(desc, 0);
		KUNIT_EXPECT_FALSE(test,
				   cpumask_test_cpu(0, desc->percpu_enabled));

		irq_disable(desc);
		KUNIT_EXPECT_TRUE(test, irqd_irq_disabled(data));
		KUNIT_EXPECT_TRUE(test, irqd_irq_masked(data));

		irq_shutdown(desc);
		KUNIT_EXPECT_FALSE(test, irqd_is_started(data));
		KUNIT_EXPECT_TRUE(test, irqd_irq_disabled(data));
		KUNIT_EXPECT_TRUE(test, irqd_irq_masked(data));
		KUNIT_EXPECT_EQ(test, 1, READ_ONCE(desc->depth));

		irq_shutdown_and_deactivate(desc);
		KUNIT_EXPECT_FALSE(test, irqd_is_activated(data));

		KUNIT_EXPECT_EQ(test, 0, irq_activate(desc));
		irq_startup_managed(desc);
		KUNIT_EXPECT_TRUE(test, irqd_is_started(data));
		KUNIT_EXPECT_EQ(test, 0, READ_ONCE(desc->depth));

		irq_shutdown(desc);
		KUNIT_EXPECT_FALSE(test, irqd_is_started(data));
		KUNIT_EXPECT_EQ(test, 0, irq_activate_and_startup(desc, false));
		KUNIT_EXPECT_TRUE(test, irqd_is_started(data));
		irq_shutdown_and_deactivate(desc);
		KUNIT_EXPECT_FALSE(test, irqd_is_activated(data));
	}

	KUNIT_EXPECT_GT(test, calls.startup, 0);
	KUNIT_EXPECT_GT(test, calls.shutdown, 0);
	KUNIT_EXPECT_GT(test, calls.mask, 0);
	KUNIT_EXPECT_GT(test, calls.unmask, 0);
	KUNIT_EXPECT_GT(test, calls.mask_ack, 0);
	KUNIT_EXPECT_GT(test, calls.eoi, 0);
	KUNIT_EXPECT_GT(test, calls.enable, 0);
	KUNIT_EXPECT_GT(test, calls.disable, 0);

	kfree(desc->percpu_enabled);
	desc->percpu_enabled = NULL;
	irq_free_descs(virq, 1);
}

#ifdef CONFIG_RUST_IRQ_CHIP_TRANSITION_STATE

static void irq_chip_trans_test_expect_stage(struct kunit *test,
					     struct irq_chip_ctx *context,
					     unsigned int stage,
					     unsigned int expected)
{
	KUNIT_EXPECT_EQ_MSG(test, expected,
			    READ_ONCE(context->stage_counts[stage]),
			    "IRQ chip transition stage %u", stage);
}

static void irq_chip_trans_test_setup_context(struct irq_chip_ctx *context,
					      unsigned int state, int depth,
					      unsigned int callback_mask)
{
	rust_irq_chip_test_reset(context, state, depth);
	WRITE_ONCE(context->callback_mask, callback_mask);
	WRITE_ONCE(context->callback_result, 0);
	WRITE_ONCE(context->domain_result, 0);
	WRITE_ONCE(context->affinity_result, 0);
	WRITE_ONCE(context->affinity_online, true);
	WRITE_ONCE(context->chip_flags, 0UL);
}

static void irq_chip_trans_test_startup_state(struct kunit *test)
{
	struct irq_chip_ctx context;
	unsigned int callbacks = IRQ_CHIP_TRANSITION_TEST_CALLBACK(
		RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_STARTUP);

	irq_chip_trans_test_setup_context(
		&context, IRQD_ACTIVATED | IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED,
		0, callbacks);
	KUNIT_EXPECT_EQ(test, 0,
			rust_irq_chip_test_startup(&context, false, false));
	KUNIT_EXPECT_EQ(test, IRQD_ACTIVATED | IRQD_IRQ_STARTED,
			READ_ONCE(context.state));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_STARTUP]));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.setup_affinity_calls));
	irq_chip_trans_test_expect_stage(
		test, &context,
		RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_PRE_AFFINITY, 0);
	irq_chip_trans_test_expect_stage(
		test, &context,
		RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_POST_AFFINITY, 1);

	KUNIT_EXPECT_EQ(test, 0,
			rust_irq_chip_test_startup(&context, true, false));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.resend_checks));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_STARTUP]));

	irq_chip_trans_test_setup_context(
		&context, IRQD_ACTIVATED | IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED,
		0,
		IRQ_CHIP_TRANSITION_TEST_CALLBACK(
			RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_ENABLE));
	KUNIT_EXPECT_EQ(test, 0,
			rust_irq_chip_test_startup(&context, false, false));
	KUNIT_EXPECT_EQ(test, IRQD_ACTIVATED | IRQD_IRQ_STARTED,
			READ_ONCE(context.state));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_ENABLE]));
	irq_chip_trans_test_expect_stage(
		test, &context,
		RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_ENABLE, 1);

	irq_chip_trans_test_setup_context(
		&context, IRQD_ACTIVATED | IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED,
		0,
		IRQ_CHIP_TRANSITION_TEST_CALLBACK(
			RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_UNMASK));
	KUNIT_EXPECT_EQ(test, 0,
			rust_irq_chip_test_startup(&context, false, false));
	KUNIT_EXPECT_EQ(test, IRQD_ACTIVATED | IRQD_IRQ_STARTED,
			READ_ONCE(context.state));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_UNMASK]));

	irq_chip_trans_test_setup_context(
		&context, IRQD_ACTIVATED | IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED,
		0, callbacks);
	WRITE_ONCE(context.chip_flags, IRQCHIP_AFFINITY_PRE_STARTUP);
	KUNIT_EXPECT_EQ(test, 0,
			rust_irq_chip_test_startup(&context, false, false));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.setup_affinity_calls));
	irq_chip_trans_test_expect_stage(
		test, &context,
		RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_PRE_AFFINITY, 1);
	irq_chip_trans_test_expect_stage(
		test, &context,
		RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_POST_AFFINITY, 0);
}

static void irq_chip_trans_test_managed_activation_state(struct kunit *test)
{
	struct irq_chip_ctx context;
	unsigned int callbacks = IRQ_CHIP_TRANSITION_TEST_CALLBACK(
		RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_STARTUP);

	if (!IS_ENABLED(CONFIG_SMP)) {
		kunit_skip(test, "managed startup requires CONFIG_SMP");
		return;
	}

	irq_chip_trans_test_setup_context(
		&context,
		IRQD_AFFINITY_MANAGED | IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED, 0,
		callbacks);
	KUNIT_EXPECT_EQ(test, 0,
			rust_irq_chip_test_startup(&context, false, false));
	KUNIT_EXPECT_EQ(
		test, IRQD_ACTIVATED | IRQD_AFFINITY_MANAGED | IRQD_IRQ_STARTED,
		READ_ONCE(context.state));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.domain_activate_calls));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.managed_affinity_calls));

	irq_chip_trans_test_setup_context(
		&context,
		IRQD_AFFINITY_MANAGED | IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED, 0,
		callbacks);
	WRITE_ONCE(context.affinity_online, false);
	KUNIT_EXPECT_EQ(test, 0,
			rust_irq_chip_test_startup(&context, false, false));
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(context.depth));
	KUNIT_EXPECT_TRUE(test,
			  READ_ONCE(context.state) & IRQD_MANAGED_SHUTDOWN);
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(context.domain_activate_calls));
	KUNIT_EXPECT_EQ(
		test, 0U,
		READ_ONCE(
			context.warn_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_WARN_MANAGED_FORCE]));

	WRITE_ONCE(context.affinity_online, false);
	KUNIT_EXPECT_EQ(test, 0,
			rust_irq_chip_test_startup(&context, false, true));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.warn_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_WARN_MANAGED_FORCE]));

	irq_chip_trans_test_setup_context(
		&context,
		IRQD_AFFINITY_MANAGED | IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED, 0,
		callbacks);
	WRITE_ONCE(context.domain_result, -EIO);
	KUNIT_EXPECT_EQ(test, 0,
			rust_irq_chip_test_startup(&context, false, false));
	KUNIT_EXPECT_TRUE(test,
			  READ_ONCE(context.state) & IRQD_MANAGED_SHUTDOWN);
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.warn_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_WARN_MANAGED_ACTIVATE]));

	irq_chip_trans_test_setup_context(&context, 0, 0, 0);
	KUNIT_EXPECT_EQ(test, 0, rust_irq_chip_test_activate(&context));
	KUNIT_EXPECT_TRUE(test, READ_ONCE(context.state) & IRQD_ACTIVATED);
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.domain_activate_calls));

	irq_chip_trans_test_setup_context(&context, 0, 0, 0);
	WRITE_ONCE(context.domain_result, -EIO);
	KUNIT_EXPECT_EQ(test, -EIO, rust_irq_chip_test_activate(&context));
	KUNIT_EXPECT_FALSE(test, READ_ONCE(context.state) & IRQD_ACTIVATED);

	irq_chip_trans_test_setup_context(&context, IRQD_AFFINITY_MANAGED, 0,
					  0);
	KUNIT_EXPECT_EQ(test, 0, rust_irq_chip_test_activate(&context));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(context.domain_activate_calls));

	irq_chip_trans_test_setup_context(
		&context, IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED, 0, callbacks);
	WRITE_ONCE(context.domain_result, -EIO);
	KUNIT_EXPECT_EQ(test, 0,
			rust_irq_chip_test_activate_and_startup(&context,
								false));
	KUNIT_EXPECT_EQ(
		test, 0U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_STARTUP]));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.warn_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_WARN_ACTIVATE_FAILED]));

	irq_chip_trans_test_setup_context(
		&context, IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED, 0, callbacks);
	KUNIT_EXPECT_EQ(test, 0,
			rust_irq_chip_test_activate_and_startup(&context,
								false));
	KUNIT_EXPECT_EQ(test, IRQD_ACTIVATED | IRQD_IRQ_STARTED,
			READ_ONCE(context.state));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_STARTUP]));
}

static void irq_chip_trans_test_mask_disable_shutdown_state(struct kunit *test)
{
	struct irq_chip_ctx context;
	unsigned int mask_callback = IRQ_CHIP_TRANSITION_TEST_CALLBACK(
		RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK);
	unsigned int unmask_callback = IRQ_CHIP_TRANSITION_TEST_CALLBACK(
		RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_UNMASK);
	unsigned int mask_ack_callback = IRQ_CHIP_TRANSITION_TEST_CALLBACK(
		RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK_ACK);
	unsigned int ack_callback = IRQ_CHIP_TRANSITION_TEST_CALLBACK(
		RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_ACK);
	unsigned int disable_callback = IRQ_CHIP_TRANSITION_TEST_CALLBACK(
		RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_DISABLE);
	unsigned int shutdown_callback = IRQ_CHIP_TRANSITION_TEST_CALLBACK(
		RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_SHUTDOWN);
	unsigned int enable_callback = IRQ_CHIP_TRANSITION_TEST_CALLBACK(
		RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_ENABLE);
	unsigned int eoi_callback = IRQ_CHIP_TRANSITION_TEST_CALLBACK(
		RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_EOI);

	irq_chip_trans_test_setup_context(&context, 0, 0,
					  mask_callback | unmask_callback);
	rust_irq_chip_test_mask(&context);
	KUNIT_EXPECT_TRUE(test, READ_ONCE(context.state) & IRQD_IRQ_MASKED);
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK]));
	rust_irq_chip_test_mask(&context);
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK]));
	rust_irq_chip_test_unmask(&context);
	KUNIT_EXPECT_FALSE(test, READ_ONCE(context.state) & IRQD_IRQ_MASKED);

	irq_chip_trans_test_setup_context(&context, 0, 0, 0);
	rust_irq_chip_test_mask(&context);
	KUNIT_EXPECT_FALSE(test, READ_ONCE(context.state) & IRQD_IRQ_MASKED);

	irq_chip_trans_test_setup_context(&context, 0, 0, mask_ack_callback);
	rust_irq_chip_test_mask_ack(&context);
	KUNIT_EXPECT_TRUE(test, READ_ONCE(context.state) & IRQD_IRQ_MASKED);
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK_ACK]));
	KUNIT_EXPECT_EQ(
		test, 0U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK]));

	irq_chip_trans_test_setup_context(&context, 0, 0,
					  mask_callback | ack_callback);
	rust_irq_chip_test_mask_ack(&context);
	KUNIT_EXPECT_TRUE(test, READ_ONCE(context.state) & IRQD_IRQ_MASKED);
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK]));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_ACK]));

	irq_chip_trans_test_setup_context(&context, IRQD_IRQ_MASKED, 0,
					  eoi_callback | unmask_callback);
	WRITE_ONCE(context.chip_flags, IRQCHIP_EOI_THREADED);
	rust_irq_chip_test_unmask_threaded(&context);
	KUNIT_EXPECT_FALSE(test, READ_ONCE(context.state) & IRQD_IRQ_MASKED);
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_EOI]));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_UNMASK]));

	irq_chip_trans_test_setup_context(&context, 0, 0,
					  disable_callback | mask_callback);
	WRITE_ONCE(context.disable_unlazy, false);
	rust_irq_chip_test_disable(&context);
	KUNIT_EXPECT_EQ(test, IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED,
			READ_ONCE(context.state));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_DISABLE]));
	KUNIT_EXPECT_EQ(
		test, 0U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK]));

	irq_chip_trans_test_setup_context(&context, 0, 0, mask_callback);
	WRITE_ONCE(context.disable_unlazy, false);
	rust_irq_chip_test_disable(&context);
	KUNIT_EXPECT_EQ(test, IRQD_IRQ_DISABLED, READ_ONCE(context.state));
	KUNIT_EXPECT_EQ(
		test, 0U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK]));

	irq_chip_trans_test_setup_context(&context, 0, 0, mask_callback);
	WRITE_ONCE(context.disable_unlazy, true);
	rust_irq_chip_test_disable(&context);
	KUNIT_EXPECT_EQ(test, IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED,
			READ_ONCE(context.state));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK]));

	irq_chip_trans_test_setup_context(&context, IRQD_IRQ_DISABLED, 0,
					  mask_callback);
	WRITE_ONCE(context.disable_unlazy, true);
	rust_irq_chip_test_disable(&context);
	KUNIT_EXPECT_EQ(test, IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED,
			READ_ONCE(context.state));

	irq_chip_trans_test_setup_context(&context,
					  IRQD_ACTIVATED | IRQD_IRQ_STARTED, 0,
					  shutdown_callback | disable_callback);
	rust_irq_chip_test_shutdown(&context);
	KUNIT_EXPECT_EQ(test,
			IRQD_ACTIVATED | IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED,
			READ_ONCE(context.state));
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(context.depth));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.resend_clears));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_SHUTDOWN]));
	KUNIT_EXPECT_EQ(
		test, 0U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_DISABLE]));

	irq_chip_trans_test_setup_context(&context,
					  IRQD_ACTIVATED | IRQD_IRQ_STARTED, 0,
					  disable_callback);
	rust_irq_chip_test_shutdown_and_deactivate(&context);
	KUNIT_EXPECT_FALSE(test, READ_ONCE(context.state) & IRQD_ACTIVATED);
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.domain_deactivate_calls));

	irq_chip_trans_test_setup_context(&context, 0, 0,
					  enable_callback | disable_callback);
	rust_irq_chip_test_percpu_enable(&context, 2);
	KUNIT_EXPECT_EQ(test, BIT(2), READ_ONCE(context.percpu_mask));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_ENABLE]));
	rust_irq_chip_test_percpu_disable(&context, 2);
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(context.percpu_mask));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_DISABLE]));

	irq_chip_trans_test_setup_context(&context, 0, 0,
					  unmask_callback | mask_callback);
	rust_irq_chip_test_percpu_enable(&context, 3);
	rust_irq_chip_test_percpu_disable(&context, 3);
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_UNMASK]));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			context.callback_calls
				[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK]));
}

static void irq_chip_trans_test_failure_rollback(struct kunit *test)
{
	struct irq_chip_ctx context;
	unsigned int callbacks =
		IRQ_CHIP_TRANSITION_TEST_CALLBACK(
			RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK) |
		IRQ_CHIP_TRANSITION_TEST_CALLBACK(
			RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK_ACK) |
		IRQ_CHIP_TRANSITION_TEST_CALLBACK(
			RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_UNMASK) |
		IRQ_CHIP_TRANSITION_TEST_CALLBACK(
			RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_STARTUP) |
		IRQ_CHIP_TRANSITION_TEST_CALLBACK(
			RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_DISABLE) |
		IRQ_CHIP_TRANSITION_TEST_CALLBACK(
			RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_ENABLE) |
		IRQ_CHIP_TRANSITION_TEST_CALLBACK(
			RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_EOI);

	irq_chip_trans_test_setup_context(&context, 0, 0, callbacks);
	WRITE_ONCE(context.failure_point,
		   RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_MASK_AFTER_PUBLISH);
	rust_irq_chip_test_mask(&context);
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(context.state));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.failure_count));
	rust_irq_chip_test_mask(&context);
	KUNIT_EXPECT_TRUE(test, READ_ONCE(context.state) & IRQD_IRQ_MASKED);

	irq_chip_trans_test_setup_context(&context, 0, 0, callbacks);
	WRITE_ONCE(context.failure_point,
		   RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_MASK_ACK_AFTER_PUBLISH);
	rust_irq_chip_test_mask_ack(&context);
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(context.state));
	rust_irq_chip_test_mask_ack(&context);
	KUNIT_EXPECT_TRUE(test, READ_ONCE(context.state) & IRQD_IRQ_MASKED);

	irq_chip_trans_test_setup_context(&context, IRQD_IRQ_MASKED, 0,
					  callbacks);
	WRITE_ONCE(context.failure_point,
		   RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_UNMASK_AFTER_CLEAR);
	rust_irq_chip_test_unmask(&context);
	KUNIT_EXPECT_TRUE(test, READ_ONCE(context.state) & IRQD_IRQ_MASKED);
	rust_irq_chip_test_unmask(&context);
	KUNIT_EXPECT_FALSE(test, READ_ONCE(context.state) & IRQD_IRQ_MASKED);

	irq_chip_trans_test_setup_context(
		&context, IRQD_ACTIVATED | IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED,
		0, callbacks);
	WRITE_ONCE(context.failure_point,
		   RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_STARTUP_AFTER_PUBLISH);
	KUNIT_EXPECT_EQ(test, 0,
			rust_irq_chip_test_startup(&context, false, false));
	KUNIT_EXPECT_EQ(test,
			IRQD_ACTIVATED | IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED,
			READ_ONCE(context.state));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.failure_count));
	KUNIT_EXPECT_EQ(test, 0,
			rust_irq_chip_test_startup(&context, false, false));
	KUNIT_EXPECT_TRUE(test, READ_ONCE(context.state) & IRQD_IRQ_STARTED);

	irq_chip_trans_test_setup_context(&context, 0, 0, callbacks);
	WRITE_ONCE(context.failure_point,
		   RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_DISABLE_AFTER_PUBLISH);
	rust_irq_chip_test_disable(&context);
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(context.state));
	rust_irq_chip_test_disable(&context);
	KUNIT_EXPECT_EQ(test, IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED,
			READ_ONCE(context.state));

	irq_chip_trans_test_setup_context(&context, 0, 0, callbacks);
	WRITE_ONCE(
		context.failure_point,
		RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_PERCPU_ENABLE_AFTER_PUBLISH);
	rust_irq_chip_test_percpu_enable(&context, 1);
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(context.percpu_mask));
	rust_irq_chip_test_percpu_enable(&context, 1);
	KUNIT_EXPECT_EQ(test, BIT(1), READ_ONCE(context.percpu_mask));

	WRITE_ONCE(
		context.failure_point,
		RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_PERCPU_DISABLE_AFTER_PUBLISH);
	rust_irq_chip_test_percpu_disable(&context, 1);
	KUNIT_EXPECT_EQ(test, BIT(1), READ_ONCE(context.percpu_mask));
	rust_irq_chip_test_percpu_disable(&context, 1);
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(context.percpu_mask));
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(context.failure_count));
}

struct irq_chip_trans_test_worker {
	struct irq_chip_trans_test_workers *workers;
	struct completion started;
	struct completion done;
	unsigned int index;
	int result;
};

struct irq_chip_trans_test_workers {
	struct completion gate;
	struct irq_chip_ctx contexts[IRQ_CHIP_TRANSITION_TEST_WORKERS];
	struct irq_chip_trans_test_worker
		workers[IRQ_CHIP_TRANSITION_TEST_WORKERS];
	struct task_struct *tasks[IRQ_CHIP_TRANSITION_TEST_WORKERS];
	bool task_refs[IRQ_CHIP_TRANSITION_TEST_WORKERS];
};

static const char *const
	irq_chip_trans_test_worker_names[IRQ_CHIP_TRANSITION_TEST_WORKERS] = {
		"irq-chip-transition-worker-0",
		"irq-chip-transition-worker-1",
		"irq-chip-transition-worker-2",
		"irq-chip-transition-worker-3",
	};

static int irq_chip_trans_test_worker_fn(void *data)
{
	struct irq_chip_trans_test_worker *worker = data;
	struct irq_chip_trans_test_workers *workers = worker->workers;
	struct irq_chip_ctx *context = &workers->contexts[worker->index];
	unsigned int iteration;

	complete(&worker->started);
	wait_for_completion(&workers->gate);

	for (iteration = 0; iteration < IRQ_CHIP_TRANSITION_TEST_ITERATIONS;
	     iteration++) {
		if (iteration == 0) {
			rust_irq_chip_test_activate(context);
			rust_irq_chip_test_startup(context, false, false);
		} else {
			rust_irq_chip_test_activate_and_startup(context, false);
		}
		rust_irq_chip_test_disable(context);
		rust_irq_chip_test_unmask(context);
		rust_irq_chip_test_mask(context);
		rust_irq_chip_test_mask_ack(context);
		rust_irq_chip_test_unmask_threaded(context);
		rust_irq_chip_test_percpu_enable(context, 0);
		rust_irq_chip_test_percpu_disable(context, 0);
		rust_irq_chip_test_shutdown_and_deactivate(context);
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return READ_ONCE(worker->result);
}

static void irq_chip_trans_test_stop_workers(void *data)
{
	struct irq_chip_trans_test_workers *workers = data;
	unsigned int index;

	complete_all(&workers->gate);
	for (index = 0; index < IRQ_CHIP_TRANSITION_TEST_WORKERS; index++) {
		struct task_struct *task = workers->tasks[index];

		if (!task)
			continue;
		kthread_stop(task);
		put_task_struct(task);
		workers->tasks[index] = NULL;
		workers->task_refs[index] = false;
	}
}

static void irq_chip_trans_test_concurrent_four_workers(struct kunit *test)
{
	struct irq_chip_trans_test_workers *workers;
	struct task_struct *task;
	unsigned int index;
	int ret;

	if (num_online_cpus() < IRQ_CHIP_TRANSITION_TEST_WORKERS) {
		kunit_skip(
			test,
			"four-worker IRQ chip transitions require four CPUs");
		return;
	}

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	init_completion(&workers->gate);

	for (index = 0; index < IRQ_CHIP_TRANSITION_TEST_WORKERS; index++) {
		struct irq_chip_ctx *context = &workers->contexts[index];

		irq_chip_trans_test_setup_context(
			context,
			IRQD_ACTIVATED | IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED, 0,
			IRQ_CHIP_TRANSITION_TEST_CALLBACK(
				RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_STARTUP) |
				IRQ_CHIP_TRANSITION_TEST_CALLBACK(
					RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_SHUTDOWN) |
				IRQ_CHIP_TRANSITION_TEST_CALLBACK(
					RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_ENABLE) |
				IRQ_CHIP_TRANSITION_TEST_CALLBACK(
					RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_DISABLE) |
				IRQ_CHIP_TRANSITION_TEST_CALLBACK(
					RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK) |
				IRQ_CHIP_TRANSITION_TEST_CALLBACK(
					RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_UNMASK) |
				IRQ_CHIP_TRANSITION_TEST_CALLBACK(
					RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK_ACK) |
				IRQ_CHIP_TRANSITION_TEST_CALLBACK(
					RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_EOI));
		WRITE_ONCE(context->disable_unlazy, true);
		WRITE_ONCE(context->chip_flags, IRQCHIP_EOI_THREADED);
	}

	ret = kunit_add_action_or_reset(test, irq_chip_trans_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	for (index = 0; index < IRQ_CHIP_TRANSITION_TEST_WORKERS; index++) {
		struct irq_chip_trans_test_worker *worker =
			&workers->workers[index];
		unsigned int cpu = index % num_online_cpus();

		init_completion(&worker->started);
		init_completion(&worker->done);
		worker->workers = workers;
		worker->index = index;
		WRITE_ONCE(worker->result, 0);
		task = kthread_create_on_cpu(
			irq_chip_trans_test_worker_fn, worker, cpu,
			irq_chip_trans_test_worker_names[index]);
		KUNIT_ASSERT_FALSE(test, IS_ERR(task));
		get_task_struct(task);
		workers->tasks[index] = task;
		workers->task_refs[index] = true;
		wake_up_process(task);
	}

	for (index = 0; index < IRQ_CHIP_TRANSITION_TEST_WORKERS; index++)
		KUNIT_EXPECT_TRUE(test,
				  wait_for_completion_timeout(
					  &workers->workers[index].started,
					  IRQ_CHIP_TRANSITION_TEST_TIMEOUT));

	complete_all(&workers->gate);

	for (index = 0; index < IRQ_CHIP_TRANSITION_TEST_WORKERS; index++) {
		struct task_struct *task = workers->tasks[index];
		struct irq_chip_ctx *context = &workers->contexts[index];

		ret = wait_for_completion_timeout(
			&workers->workers[index].done,
			IRQ_CHIP_TRANSITION_TEST_TIMEOUT);
		KUNIT_ASSERT_TRUE(test, ret);
		KUNIT_EXPECT_EQ(
			test, IRQ_CHIP_TRANSITION_TEST_ITERATIONS,
			READ_ONCE(
				context->callback_calls
					[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_STARTUP]));
		KUNIT_EXPECT_EQ(
			test, IRQ_CHIP_TRANSITION_TEST_ITERATIONS,
			READ_ONCE(
				context->callback_calls
					[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_SHUTDOWN]));
		KUNIT_EXPECT_EQ(
			test, IRQ_CHIP_TRANSITION_TEST_ITERATIONS,
			READ_ONCE(
				context->callback_calls
					[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_ENABLE]));
		KUNIT_EXPECT_EQ(
			test, 2 * IRQ_CHIP_TRANSITION_TEST_ITERATIONS,
			READ_ONCE(
				context->callback_calls
					[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_DISABLE]));
		KUNIT_EXPECT_EQ(
			test, IRQ_CHIP_TRANSITION_TEST_ITERATIONS,
			READ_ONCE(
				context->callback_calls
					[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK]));
		KUNIT_EXPECT_EQ(
			test, 2 * IRQ_CHIP_TRANSITION_TEST_ITERATIONS,
			READ_ONCE(
				context->callback_calls
					[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_UNMASK]));
		KUNIT_EXPECT_EQ(
			test, IRQ_CHIP_TRANSITION_TEST_ITERATIONS,
			READ_ONCE(
				context->callback_calls
					[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK_ACK]));
		KUNIT_EXPECT_EQ(
			test, IRQ_CHIP_TRANSITION_TEST_ITERATIONS,
			READ_ONCE(
				context->callback_calls
					[RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_EOI]));
		KUNIT_EXPECT_EQ(test, IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED,
				READ_ONCE(context->state));
		KUNIT_EXPECT_EQ(test, 1, READ_ONCE(context->depth));
		KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(context->percpu_mask));
		KUNIT_EXPECT_EQ(test, IRQ_CHIP_TRANSITION_TEST_ITERATIONS,
				READ_ONCE(context->domain_activate_calls));
		KUNIT_EXPECT_EQ(test, IRQ_CHIP_TRANSITION_TEST_ITERATIONS,
				READ_ONCE(context->domain_deactivate_calls));
		KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(context->failure_count));
		kthread_stop(task);
		put_task_struct(task);
		workers->tasks[index] = NULL;
		workers->task_refs[index] = false;
	}
}

#endif /* CONFIG_RUST_IRQ_CHIP_TRANSITION_STATE */

static struct kunit_case irq_chip_transition_state_test_cases[] = {
	KUNIT_CASE(irq_chip_trans_test_public_lifecycle),
#ifdef CONFIG_RUST_IRQ_CHIP_TRANSITION_STATE
	KUNIT_CASE(irq_chip_trans_test_startup_state),
	KUNIT_CASE(irq_chip_trans_test_managed_activation_state),
	KUNIT_CASE(irq_chip_trans_test_mask_disable_shutdown_state),
	KUNIT_CASE(irq_chip_trans_test_failure_rollback),
	KUNIT_CASE(irq_chip_trans_test_concurrent_four_workers),
#endif
	{}
};

static struct kunit_suite irq_chip_transition_state_test_suite = {
	.name = "irq-chip-transition-state",
	.test_cases = irq_chip_transition_state_test_cases,
};

kunit_test_suite(irq_chip_transition_state_test_suite);
