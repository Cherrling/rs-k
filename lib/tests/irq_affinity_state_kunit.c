// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cpumask.h>
#include <linux/interrupt.h>
#include <linux/irq.h>
#include <linux/irqdesc.h>
#include <linux/irqdomain.h>
#include <linux/jiffies.h>
#include <linux/kref.h>
#include <linux/kthread.h>
#include <linux/numa.h>
#include <linux/sched.h>
#include <linux/slab.h>
#include <linux/string.h>
#include <linux/topology.h>
#include <linux/workqueue.h>

#include <linux/irq-affinity-state-rust.h>

#include "../../kernel/irq/internals.h"

#define W7_IQA_BAD_IRQ 0x70000000U
#define W7_IQA_TIMEOUT (5 * HZ)
#define W7_IQA_WORKERS 4
#define W7_IQA_ITERATIONS 4

struct w7_iqa_chip {
	struct irq_chip chip;
	int affinity_result;
	int vcpu_result;
	bool update_effective;
	atomic_t affinity_calls;
	atomic_t affinity_force;
	atomic_t vcpu_calls;
	struct cpumask affinity_seen;
	struct irq_data *vcpu_data;
};

struct w7_iqa_notify {
	struct irq_affinity_notify notify;
	atomic_t notify_calls;
	atomic_t release_calls;
	struct completion done;
	struct cpumask seen;
};

struct w7_iqa_case {
	struct w7_iqa_chip chip;
	struct w7_iqa_chip parent_chip;
	struct w7_iqa_notify notify;
	struct w7_iqa_notify notify2;
	struct irq_data parent_data;
	struct irq_affinity_desc affinity_desc;
	struct cpumask cpu0;
	struct cpumask empty;
	struct cpumask saved;
	int virq;
	bool notify_registered;
};

struct w7_iqa_worker {
	struct completion done;
	unsigned int index;
	bool success;
};

static struct w7_iqa_chip *w7_iqa_chip_from_data(struct irq_data *data)
{
	return container_of(data->chip, struct w7_iqa_chip, chip);
}

static int w7_iqa_chip_set_affinity(struct irq_data *data,
				    const struct cpumask *mask, bool force)
{
	struct w7_iqa_chip *ctx = w7_iqa_chip_from_data(data);

	atomic_inc(&ctx->affinity_calls);
	atomic_set(&ctx->affinity_force, force);
	cpumask_copy(&ctx->affinity_seen, mask);
	if (ctx->update_effective)
		irq_data_update_effective_affinity(data, mask);

	return ctx->affinity_result;
}

static int w7_iqa_chip_set_vcpu_affinity(struct irq_data *data, void *vcpu_info)
{
	struct w7_iqa_chip *ctx = w7_iqa_chip_from_data(data);

	atomic_inc(&ctx->vcpu_calls);
	ctx->vcpu_data = data;
	return ctx->vcpu_result;
}

static void w7_iqa_chip_init(struct w7_iqa_chip *ctx, const char *name)
{
	memset(ctx, 0, sizeof(*ctx));
	ctx->chip.name = name;
	ctx->chip.irq_set_affinity = w7_iqa_chip_set_affinity;
	ctx->chip.irq_set_vcpu_affinity = w7_iqa_chip_set_vcpu_affinity;
	ctx->affinity_result = IRQ_SET_MASK_OK;
	ctx->update_effective = true;
	atomic_set(&ctx->affinity_calls, 0);
	atomic_set(&ctx->affinity_force, 0);
	atomic_set(&ctx->vcpu_calls, 0);
}

static void w7_iqa_notify_cb(struct irq_affinity_notify *notify,
			     const cpumask_t *mask)
{
	struct w7_iqa_notify *ctx =
		container_of(notify, struct w7_iqa_notify, notify);

	cpumask_copy(&ctx->seen, mask);
	atomic_inc(&ctx->notify_calls);
	complete(&ctx->done);
}

static void w7_iqa_notify_release(struct kref *ref)
{
	struct irq_affinity_notify *notify =
		container_of(ref, struct irq_affinity_notify, kref);
	struct w7_iqa_notify *ctx =
		container_of(notify, struct w7_iqa_notify, notify);

	atomic_inc(&ctx->release_calls);
}

static void w7_iqa_notify_init(struct w7_iqa_notify *ctx)
{
	memset(ctx, 0, sizeof(*ctx));
	ctx->notify.notify = w7_iqa_notify_cb;
	ctx->notify.release = w7_iqa_notify_release;
	atomic_set(&ctx->notify_calls, 0);
	atomic_set(&ctx->release_calls, 0);
	init_completion(&ctx->done);
}

static void w7_iqa_clear_states(struct w7_iqa_case *ctx)
{
	struct irq_desc *desc = irq_to_desc(ctx->virq);
	struct irq_data *data = irq_desc_get_irq_data(desc);

	irqd_clear(data, IRQD_SETAFFINITY_PENDING | IRQD_ACTIVATED |
				 IRQD_NO_BALANCING | IRQD_PER_CPU |
				 IRQD_AFFINITY_SET | IRQD_AFFINITY_MANAGED |
				 IRQD_MANAGED_SHUTDOWN | IRQD_IRQ_STARTED |
				 IRQD_SINGLE_TARGET |
				 IRQD_AFFINITY_ON_ACTIVATE);
	irq_data_update_affinity(data, cpu_online_mask);
	irq_data_update_effective_affinity(data, cpu_online_mask);
#ifdef CONFIG_GENERIC_PENDING_IRQ
	cpumask_clear(desc->pending_mask);
#endif
	desc->affinity_hint = NULL;
	desc->irq_data.parent_data = NULL;
}

static struct w7_iqa_case *w7_iqa_case_alloc(const char *name)
{
	struct w7_iqa_case *ctx;
	struct irq_desc *desc;
	struct irq_data *data;

	ctx = kzalloc_obj(*ctx);
	if (!ctx)
		return NULL;

	w7_iqa_chip_init(&ctx->chip, name);
	w7_iqa_chip_init(&ctx->parent_chip, "w7-iqaff-parent");
	cpumask_copy(&ctx->cpu0, cpumask_of(0));
	cpumask_clear(&ctx->empty);

	ctx->virq = irq_domain_alloc_descs(-1, 1, 0, NUMA_NO_NODE, NULL);
	if (ctx->virq < 0) {
		kfree(ctx);
		return NULL;
	}

	desc = irq_to_desc(ctx->virq);
	if (!desc) {
		irq_free_desc(ctx->virq);
		kfree(ctx);
		return NULL;
	}

	desc->affinity_notify = NULL;
	irq_set_chip_and_handler(ctx->virq, &ctx->chip.chip, handle_simple_irq);
	data = irq_desc_get_irq_data(desc);
	irqd_clear(data, IRQD_SETAFFINITY_PENDING | IRQD_ACTIVATED |
				 IRQD_NO_BALANCING | IRQD_PER_CPU |
				 IRQD_AFFINITY_SET | IRQD_AFFINITY_MANAGED |
				 IRQD_MANAGED_SHUTDOWN | IRQD_IRQ_STARTED |
				 IRQD_SINGLE_TARGET |
				 IRQD_AFFINITY_ON_ACTIVATE);
	irq_data_update_affinity(data, cpu_online_mask);
	irq_data_update_effective_affinity(data, cpu_online_mask);
#ifdef CONFIG_GENERIC_PENDING_IRQ
	cpumask_clear(desc->pending_mask);
#endif
	return ctx;
}

static void w7_iqa_case_free(struct w7_iqa_case *ctx)
{
	if (!ctx)
		return;
	if (ctx->notify_registered) {
		irq_set_affinity_notifier(ctx->virq, NULL);
		ctx->notify_registered = false;
	}
	irq_free_desc(ctx->virq);
	kfree(ctx);
}

#ifdef CONFIG_RUST_IRQ_AFFINITY_STATE
static void w7_iqa_test_reset(void)
{
	rust_irq_affinity_state_test_reset();
}

static void w7_iqa_expect_complete(struct kunit *test, u32 entry)
{
	KUNIT_EXPECT_GT(test,
			rust_irq_affinity_state_test_count(
				entry, RUST_IRQ_AFFINITY_STAGE_COMPLETE),
			0);
}
#else
static void w7_iqa_test_reset(void)
{
}
#endif

static void w7_iqa_expect_mask(struct kunit *test, const struct cpumask *actual,
			       const struct cpumask *expected)
{
	KUNIT_EXPECT_TRUE(test, cpumask_equal(actual, expected));
}

static void w7_iqa_test_admission(struct kunit *test)
{
	struct w7_iqa_case *ctx;
	struct irq_desc *desc;
	struct irq_data *data;

	ctx = w7_iqa_case_alloc("w7-iqaff-admission");
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	desc = irq_to_desc(ctx->virq);
	KUNIT_ASSERT_NOT_NULL(test, desc);
	data = irq_desc_get_irq_data(desc);

	w7_iqa_test_reset();
	KUNIT_EXPECT_EQ(test, 0, irq_can_set_affinity(W7_IQA_BAD_IRQ));
	KUNIT_EXPECT_FALSE(test, irq_can_set_affinity_usr(W7_IQA_BAD_IRQ));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			irq_set_affinity(W7_IQA_BAD_IRQ, cpu_online_mask));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			irq_force_affinity(W7_IQA_BAD_IRQ, cpu_online_mask));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			__irq_apply_affinity_hint(W7_IQA_BAD_IRQ,
						  cpu_online_mask, true));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			irq_set_vcpu_affinity(W7_IQA_BAD_IRQ, NULL));
	KUNIT_EXPECT_EQ(test, 0, irq_setup_affinity(NULL));

	ctx->chip.chip.irq_set_affinity = NULL;
	ctx->chip.chip.irq_set_vcpu_affinity = NULL;
	KUNIT_EXPECT_EQ(test, 0, irq_can_set_affinity(ctx->virq));
	KUNIT_EXPECT_FALSE(test, irq_can_set_affinity_usr(ctx->virq));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			irq_set_affinity(ctx->virq, cpu_online_mask));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			irq_force_affinity(ctx->virq, cpu_online_mask));
	KUNIT_EXPECT_EQ(test, -ENOSYS, irq_set_vcpu_affinity(ctx->virq, NULL));

	ctx->chip.chip.irq_set_affinity = w7_iqa_chip_set_affinity;
	KUNIT_EXPECT_EQ(test, 1, irq_can_set_affinity(ctx->virq));
	KUNIT_EXPECT_TRUE(test, irq_can_set_affinity_usr(ctx->virq));

	KUNIT_EXPECT_EQ(test, 0, irq_set_affinity(ctx->virq, cpu_online_mask));
	w7_iqa_expect_mask(test, irq_data_get_affinity_mask(data),
			   cpu_online_mask);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->chip.affinity_calls));
	KUNIT_EXPECT_TRUE(test, irqd_affinity_was_set(data));

	KUNIT_EXPECT_EQ(test, -EINVAL,
			irq_set_affinity(ctx->virq, &ctx->empty));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->chip.affinity_calls));

	ctx->chip.affinity_result = IRQ_SET_MASK_OK_NOCOPY;
	ctx->chip.update_effective = false;
	KUNIT_EXPECT_EQ(test, 0, irq_force_affinity(ctx->virq, &ctx->empty));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->chip.affinity_force));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->chip.affinity_calls));

	irqd_set(data, IRQD_AFFINITY_MANAGED);
	KUNIT_EXPECT_EQ(test, 1, irq_can_set_affinity(ctx->virq));
	KUNIT_EXPECT_FALSE(test, irq_can_set_affinity_usr(ctx->virq));
	irqd_set(data, IRQD_PER_CPU);
	KUNIT_EXPECT_EQ(test, 0, irq_can_set_affinity(ctx->virq));
	irqd_clear(data, IRQD_PER_CPU);
	irqd_set(data, IRQD_NO_BALANCING);
	KUNIT_EXPECT_EQ(test, 0, irq_can_set_affinity(ctx->virq));
	irqd_clear(data, IRQD_NO_BALANCING | IRQD_AFFINITY_MANAGED);
	KUNIT_EXPECT_TRUE(test, irq_can_set_affinity_usr(ctx->virq));

	desc->istate |= IRQS_NMI;
	KUNIT_EXPECT_EQ(test, -EINVAL,
			irq_set_affinity_notifier(ctx->virq, NULL));
	desc->istate &= ~IRQS_NMI;
	w7_iqa_case_free(ctx);
}

static void w7_iqa_test_chip_responses(struct kunit *test)
{
	struct w7_iqa_case *ctx;
	struct irq_desc *desc;
	struct irq_data *data;
	unsigned int calls;
	int ret;

	ctx = w7_iqa_case_alloc("w7-iqaff-response");
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	desc = irq_to_desc(ctx->virq);
	data = irq_desc_get_irq_data(desc);
	w7_iqa_test_reset();

	ctx->chip.affinity_result = IRQ_SET_MASK_OK;
	ctx->chip.update_effective = true;
	ret = irq_set_affinity(ctx->virq, cpu_online_mask);
	KUNIT_EXPECT_EQ(test, 0, ret);
	w7_iqa_expect_mask(test, irq_data_get_affinity_mask(data),
			   cpu_online_mask);
	w7_iqa_expect_mask(test, irq_data_get_effective_affinity_mask(data),
			   cpu_online_mask);

	w7_iqa_clear_states(ctx);
	ctx->chip.affinity_result = IRQ_SET_MASK_OK_DONE;
	ret = irq_set_affinity(ctx->virq, &ctx->cpu0);
	KUNIT_EXPECT_EQ(test, 0, ret);
	w7_iqa_expect_mask(test, irq_data_get_affinity_mask(data), &ctx->cpu0);

	w7_iqa_clear_states(ctx);
	ctx->chip.affinity_result = IRQ_SET_MASK_OK;
	ret = irq_set_affinity(ctx->virq, &ctx->cpu0);
	KUNIT_EXPECT_EQ(test, 0, ret);
	ctx->chip.affinity_result = IRQ_SET_MASK_OK_NOCOPY;
	ret = irq_set_affinity(ctx->virq, cpu_online_mask);
	KUNIT_EXPECT_EQ(test, 0, ret);
	w7_iqa_expect_mask(test, irq_data_get_affinity_mask(data), &ctx->cpu0);
	w7_iqa_expect_mask(test, irq_data_get_effective_affinity_mask(data),
			   cpu_online_mask);

	w7_iqa_clear_states(ctx);
	ctx->chip.affinity_result = -EINVAL;
	ctx->chip.update_effective = false;
	cpumask_copy(desc->irq_common_data.affinity, &ctx->cpu0);
	ret = irq_set_affinity(ctx->virq, cpu_online_mask);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	w7_iqa_expect_mask(test, irq_data_get_affinity_mask(data), &ctx->cpu0);
	KUNIT_EXPECT_TRUE(test, irqd_affinity_was_set(data));

	w7_iqa_clear_states(ctx);
	ctx->chip.affinity_result = -EBUSY;
	ret = irq_set_affinity(ctx->virq, cpu_online_mask);
#ifdef CONFIG_GENERIC_PENDING_IRQ
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, irqd_is_setaffinity_pending(data));
	w7_iqa_expect_mask(test, irq_desc_get_pending_mask(desc),
			   cpu_online_mask);
	irqd_clear(data, IRQD_SETAFFINITY_PENDING);
	cpumask_clear(desc->pending_mask);
#else
	KUNIT_EXPECT_EQ(test, -EBUSY, ret);
#endif
	ret = irq_force_affinity(ctx->virq, cpu_online_mask);
	KUNIT_EXPECT_EQ(test, -EBUSY, ret);
	KUNIT_EXPECT_FALSE(test, irqd_is_setaffinity_pending(data));

	ctx->chip.affinity_result = IRQ_SET_MASK_OK;
	w7_iqa_clear_states(ctx);
	calls = atomic_read(&ctx->chip.affinity_calls);
#ifdef CONFIG_GENERIC_PENDING_IRQ
	ctx->chip.chip.flags = IRQCHIP_MOVE_DEFERRED;
	scoped_guard(raw_spinlock_irqsave, &desc->lock)
		ret = irq_set_affinity_locked(data, cpu_online_mask, false);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, irqd_is_setaffinity_pending(data));
	w7_iqa_expect_mask(test, irq_desc_get_pending_mask(desc),
			   cpu_online_mask);
	KUNIT_EXPECT_EQ(test, calls,
			(unsigned int)atomic_read(&ctx->chip.affinity_calls));
	ctx->chip.chip.flags = 0;
	irqd_clear(data, IRQD_SETAFFINITY_PENDING);
	cpumask_clear(desc->pending_mask);
#endif

	w7_iqa_clear_states(ctx);
	ctx->chip.update_effective = true;
	irqd_set(data, IRQD_AFFINITY_ON_ACTIVATE);
	calls = atomic_read(&ctx->chip.affinity_calls);
	scoped_guard(raw_spinlock_irqsave, &desc->lock)
		ret = irq_set_affinity_locked(data, cpu_online_mask, false);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, calls,
			(unsigned int)atomic_read(&ctx->chip.affinity_calls));
	w7_iqa_expect_mask(test, irq_data_get_affinity_mask(data),
			   cpu_online_mask);
	w7_iqa_expect_mask(test, irq_data_get_effective_affinity_mask(data),
			   cpu_online_mask);
	KUNIT_EXPECT_TRUE(test, irqd_affinity_was_set(data));

	ctx->chip.chip.irq_set_affinity = NULL;
	KUNIT_EXPECT_EQ(test, -EINVAL,
			irq_set_affinity(ctx->virq, cpu_online_mask));
	w7_iqa_case_free(ctx);
}

static noinline_for_stack void w7_iqa_test_hint(struct kunit *test,
						struct w7_iqa_case *ctx,
						struct irq_desc *desc,
						struct irq_data *data)
{
	const cpumask_t *mask = cpu_online_mask;

	KUNIT_EXPECT_EQ(test, 0,
			__irq_apply_affinity_hint(ctx->virq, mask, false));
	KUNIT_EXPECT_PTR_EQ(test, mask, desc->affinity_hint);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->chip.affinity_calls));

	KUNIT_EXPECT_EQ(test, 0,
			__irq_apply_affinity_hint(ctx->virq, mask, true));
	KUNIT_EXPECT_PTR_EQ(test, mask, desc->affinity_hint);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->chip.affinity_calls));
	w7_iqa_expect_mask(test, irq_data_get_affinity_mask(data), mask);

	KUNIT_EXPECT_EQ(test, 0,
			__irq_apply_affinity_hint(ctx->virq, NULL, true));
	KUNIT_EXPECT_NULL(test, desc->affinity_hint);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->chip.affinity_calls));

	ctx->chip.affinity_result = -EINVAL;
	KUNIT_EXPECT_EQ(test, 0,
			__irq_apply_affinity_hint(ctx->virq, mask, true));
	KUNIT_EXPECT_PTR_EQ(test, mask, desc->affinity_hint);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->chip.affinity_calls));
	ctx->chip.affinity_result = IRQ_SET_MASK_OK;
}

static noinline_for_stack void w7_iqa_test_vcpu(struct kunit *test,
						struct w7_iqa_case *ctx,
						struct irq_desc *desc,
						struct irq_data *data)
{
	ctx->parent_data.chip = &ctx->parent_chip.chip;
	ctx->parent_data.common = &desc->irq_common_data;
	ctx->parent_chip.chip.irq_set_affinity = NULL;
	ctx->parent_chip.vcpu_result = 73;
	data->parent_data = &ctx->parent_data;
	ctx->chip.chip.irq_set_vcpu_affinity = NULL;
	KUNIT_EXPECT_EQ(test, 73, irq_set_vcpu_affinity(ctx->virq, &ctx->virq));
	KUNIT_EXPECT_PTR_EQ(test, &ctx->parent_data,
			    ctx->parent_chip.vcpu_data);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->parent_chip.vcpu_calls));

	ctx->chip.chip.irq_set_vcpu_affinity = w7_iqa_chip_set_vcpu_affinity;
	ctx->chip.vcpu_result = 41;
	KUNIT_EXPECT_EQ(test, 41, irq_set_vcpu_affinity(ctx->virq, &ctx->virq));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->chip.vcpu_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->parent_chip.vcpu_calls));

	ctx->chip.chip.irq_set_vcpu_affinity = NULL;
	ctx->parent_chip.chip.irq_set_vcpu_affinity = NULL;
	KUNIT_EXPECT_EQ(test, -ENOSYS, irq_set_vcpu_affinity(ctx->virq, NULL));
	data->parent_data = NULL;
}

static noinline_for_stack void w7_iqa_test_notifier(struct kunit *test,
						    struct w7_iqa_case *ctx,
						    struct irq_desc *desc)
{
	w7_iqa_notify_init(&ctx->notify);
	KUNIT_EXPECT_EQ(test, 0,
			irq_set_affinity_notifier(ctx->virq,
						  &ctx->notify.notify));
	ctx->notify_registered = true;
	KUNIT_EXPECT_EQ(test, 0, irq_set_affinity(ctx->virq, cpu_online_mask));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(&ctx->notify.done,
							    W7_IQA_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->notify.notify_calls));
	w7_iqa_expect_mask(test, &ctx->notify.seen, cpu_online_mask);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->notify.release_calls));

	KUNIT_EXPECT_EQ(test, 0, irq_set_affinity_notifier(ctx->virq, NULL));
	ctx->notify_registered = false;
	KUNIT_EXPECT_NULL(test, desc->affinity_notify);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->notify.release_calls));

	w7_iqa_notify_init(&ctx->notify);
	w7_iqa_notify_init(&ctx->notify2);
	KUNIT_EXPECT_EQ(test, 0,
			irq_set_affinity_notifier(ctx->virq,
						  &ctx->notify.notify));
	KUNIT_EXPECT_EQ(test, 0,
			irq_set_affinity_notifier(ctx->virq,
						  &ctx->notify2.notify));
	KUNIT_EXPECT_PTR_EQ(test, &ctx->notify2.notify, desc->affinity_notify);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->notify.release_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->notify2.release_calls));
	KUNIT_EXPECT_EQ(test, 0, irq_set_affinity_notifier(ctx->virq, NULL));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->notify2.release_calls));
	KUNIT_EXPECT_NULL(test, desc->affinity_notify);
}

static void w7_iqa_test_hint_vcpu_notifier(struct kunit *test)
{
	struct w7_iqa_case *ctx;
	struct irq_desc *desc;
	struct irq_data *data;

	ctx = w7_iqa_case_alloc("w7-iqaff-hint");
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	desc = irq_to_desc(ctx->virq);
	data = irq_desc_get_irq_data(desc);
	w7_iqa_test_reset();

	w7_iqa_test_hint(test, ctx, desc, data);
	w7_iqa_test_vcpu(test, ctx, desc, data);
	w7_iqa_test_notifier(test, ctx, desc);
	w7_iqa_case_free(ctx);
}

static void w7_iqa_test_setup(struct kunit *test)
{
	struct w7_iqa_case *ctx;
	struct irq_desc *desc;
	struct irq_data *data;
	unsigned int calls;

	ctx = w7_iqa_case_alloc("w7-iqaff-setup");
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	desc = irq_to_desc(ctx->virq);
	data = irq_desc_get_irq_data(desc);
	w7_iqa_test_reset();
	cpumask_copy(&ctx->saved, irq_default_affinity);

	cpumask_copy(irq_default_affinity, &ctx->cpu0);
	irq_data_update_affinity(data, &ctx->empty);
	atomic_set(&ctx->chip.affinity_calls, 0);
	scoped_guard(raw_spinlock_irqsave, &desc->lock) {
		KUNIT_EXPECT_EQ(test, 0, irq_setup_affinity(desc));
	}
	w7_iqa_expect_mask(test, irq_data_get_affinity_mask(data), &ctx->cpu0);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->chip.affinity_calls));

	w7_iqa_clear_states(ctx);
	cpumask_copy(desc->irq_common_data.affinity, &ctx->cpu0);
	irqd_set(data, IRQD_AFFINITY_SET);
	cpumask_clear(irq_default_affinity);
	atomic_set(&ctx->chip.affinity_calls, 0);
	scoped_guard(raw_spinlock_irqsave, &desc->lock) {
		KUNIT_EXPECT_EQ(test, 0, irq_setup_affinity(desc));
	}
	w7_iqa_expect_mask(test, irq_data_get_affinity_mask(data), &ctx->cpu0);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->chip.affinity_calls));

	cpumask_copy(irq_default_affinity, &ctx->cpu0);
	w7_iqa_clear_states(ctx);
	irq_data_update_affinity(data, &ctx->empty);
	irqd_set(data, IRQD_AFFINITY_MANAGED | IRQD_AFFINITY_SET);
	atomic_set(&ctx->chip.affinity_calls, 0);
	scoped_guard(raw_spinlock_irqsave, &desc->lock) {
		KUNIT_EXPECT_EQ(test, 0, irq_setup_affinity(desc));
	}
	w7_iqa_expect_mask(test, irq_data_get_affinity_mask(data), &ctx->cpu0);
	KUNIT_EXPECT_FALSE(test, irqd_affinity_was_set(data));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->chip.affinity_calls));

	w7_iqa_clear_states(ctx);
	ctx->chip.chip.irq_set_affinity = NULL;
	calls = atomic_read(&ctx->chip.affinity_calls);
	scoped_guard(raw_spinlock_irqsave, &desc->lock) {
		KUNIT_EXPECT_EQ(test, 0, irq_setup_affinity(desc));
	}
	KUNIT_EXPECT_EQ(test, calls,
			(unsigned int)atomic_read(&ctx->chip.affinity_calls));
	ctx->chip.chip.irq_set_affinity = w7_iqa_chip_set_affinity;

#ifdef CONFIG_NUMA
	desc->irq_common_data.node = cpu_to_node(0);
	w7_iqa_clear_states(ctx);
	irq_data_update_affinity(data, &ctx->empty);
	scoped_guard(raw_spinlock_irqsave, &desc->lock) {
		KUNIT_EXPECT_EQ(test, 0, irq_setup_affinity(desc));
	}
	KUNIT_EXPECT_TRUE(test,
			  cpumask_subset(irq_data_get_affinity_mask(data),
					 cpumask_of_node(cpu_to_node(0))));
#endif

	cpumask_copy(irq_default_affinity, &ctx->saved);
	w7_iqa_case_free(ctx);
}

static void w7_iqa_test_update_desc(struct kunit *test)
{
	struct w7_iqa_case *ctx;
	struct irq_desc *desc;
	struct irq_data *data;
	int ret;

	ctx = w7_iqa_case_alloc("w7-iqaff-update");
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	desc = irq_to_desc(ctx->virq);
	data = irq_desc_get_irq_data(desc);
	w7_iqa_test_reset();
	w7_iqa_clear_states(ctx);
	cpumask_copy(&ctx->affinity_desc.mask, &ctx->cpu0);
	ctx->affinity_desc.is_managed = 1;

	ret = irq_update_affinity_desc(ctx->virq, &ctx->affinity_desc);
	if (IS_ENABLED(CONFIG_GENERIC_IRQ_RESERVATION_MODE)) {
		KUNIT_EXPECT_EQ(test, -EOPNOTSUPP, ret);
		KUNIT_EXPECT_FALSE(test, irqd_affinity_is_managed(data));
		w7_iqa_case_free(ctx);
		return;
	}

	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, irqd_affinity_is_managed(data));
	KUNIT_EXPECT_EQ(test, -EBUSY,
			irq_update_affinity_desc(ctx->virq,
						 &ctx->affinity_desc));
	irqd_clear(data, IRQD_AFFINITY_MANAGED | IRQD_MANAGED_SHUTDOWN);
	irqd_set(data, IRQD_IRQ_STARTED);
	KUNIT_EXPECT_EQ(test, -EBUSY,
			irq_update_affinity_desc(ctx->virq,
						 &ctx->affinity_desc));
	irqd_clear(data, IRQD_IRQ_STARTED);
	irqd_set(data, IRQD_ACTIVATED);
	ctx->affinity_desc.is_managed = 0;
	cpumask_copy(&ctx->affinity_desc.mask, cpu_online_mask);
	KUNIT_EXPECT_EQ(test, 0,
			irq_update_affinity_desc(ctx->virq,
						 &ctx->affinity_desc));
	KUNIT_EXPECT_TRUE(test, irqd_is_activated(data));
	w7_iqa_expect_mask(test, irq_data_get_affinity_mask(data),
			   cpu_online_mask);
	w7_iqa_case_free(ctx);
}

static bool w7_iqa_worker_iteration(struct w7_iqa_case *ctx)
{
	struct irq_desc *desc = irq_to_desc(ctx->virq);
	struct irq_data *data = irq_desc_get_irq_data(desc);
	int ret;

	if (irq_can_set_affinity(ctx->virq) != 1 ||
	    !irq_can_set_affinity_usr(ctx->virq))
		return false;
	if (irq_set_affinity(ctx->virq, cpu_online_mask) ||
	    irq_force_affinity(ctx->virq, cpu_online_mask))
		return false;
	if (__irq_apply_affinity_hint(ctx->virq, cpu_online_mask, true))
		return false;

	scoped_guard(raw_spinlock_irqsave, &desc->lock)
		ret = irq_do_set_affinity(data, cpu_online_mask, false);
	if (ret)
		return false;
	scoped_guard(raw_spinlock_irqsave, &desc->lock)
		ret = irq_setup_affinity(desc);
	if (ret)
		return false;

	cpumask_copy(&ctx->affinity_desc.mask, cpu_online_mask);
	ctx->affinity_desc.is_managed = 0;
	ret = irq_update_affinity_desc(ctx->virq, &ctx->affinity_desc);
	if (IS_ENABLED(CONFIG_GENERIC_IRQ_RESERVATION_MODE)) {
		if (ret != -EOPNOTSUPP)
			return false;
	} else if (ret) {
		return false;
	}

	return irq_set_vcpu_affinity(ctx->virq, NULL) == 0;
}

static int w7_iqa_workerfn(void *data)
{
	struct w7_iqa_worker *worker = data;
	struct w7_iqa_case *ctx;
	unsigned int iteration;

	worker->success = true;
	ctx = w7_iqa_case_alloc("w7-iqaff-worker");
	if (!ctx) {
		worker->success = false;
		goto done;
	}

	for (iteration = 0; iteration < W7_IQA_ITERATIONS; iteration++) {
		if (!w7_iqa_worker_iteration(ctx)) {
			worker->success = false;
			break;
		}
	}
	w7_iqa_case_free(ctx);

done:
	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void w7_iqa_test_concurrent(struct kunit *test)
{
	struct w7_iqa_worker workers[W7_IQA_WORKERS];
	struct task_struct *tasks[W7_IQA_WORKERS] = {};
	unsigned int index;
	bool created = true;

	w7_iqa_test_reset();
	for (index = 0; index < W7_IQA_WORKERS; index++) {
		memset(&workers[index], 0, sizeof(workers[index]));
		workers[index].index = index;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(w7_iqa_workerfn, &workers[index],
					   "w7-iqaff-worker-%u", index);
		if (IS_ERR(tasks[index])) {
			tasks[index] = NULL;
			created = false;
			break;
		}
	}

	for (index = 0; index < W7_IQA_WORKERS; index++) {
		if (!tasks[index])
			continue;
		KUNIT_EXPECT_TRUE(
			test, wait_for_completion_timeout(&workers[index].done,
							  W7_IQA_TIMEOUT));
		KUNIT_EXPECT_TRUE(test, workers[index].success);
	}
	for (index = 0; index < W7_IQA_WORKERS; index++)
		if (tasks[index])
			kthread_stop(tasks[index]);
	KUNIT_EXPECT_TRUE(test, created);

#ifdef CONFIG_RUST_IRQ_AFFINITY_STATE
	w7_iqa_expect_complete(test, RUST_IRQ_AFFINITY_ENTRY_CAN_SET);
	w7_iqa_expect_complete(test, RUST_IRQ_AFFINITY_ENTRY_CAN_SET_USR);
	w7_iqa_expect_complete(test, RUST_IRQ_AFFINITY_ENTRY_DO_SET);
	w7_iqa_expect_complete(test, RUST_IRQ_AFFINITY_ENTRY_SET_LOCKED);
	w7_iqa_expect_complete(test, RUST_IRQ_AFFINITY_ENTRY_SET);
	w7_iqa_expect_complete(test, RUST_IRQ_AFFINITY_ENTRY_FORCE);
	w7_iqa_expect_complete(test, RUST_IRQ_AFFINITY_ENTRY_APPLY_HINT);
	w7_iqa_expect_complete(test, RUST_IRQ_AFFINITY_ENTRY_SETUP);
	w7_iqa_expect_complete(test, RUST_IRQ_AFFINITY_ENTRY_VCPU);
#endif
}

#ifdef CONFIG_RUST_IRQ_AFFINITY_STATE

static void w7_iqa_test_observe_all(struct kunit *test)
{
	struct w7_iqa_case *ctx;
	struct irq_desc *desc;
	struct irq_data *data;
	int ret;

	ctx = w7_iqa_case_alloc("w7-iqaff-observe");
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	desc = irq_to_desc(ctx->virq);
	data = irq_desc_get_irq_data(desc);
	w7_iqa_test_reset();
	w7_iqa_clear_states(ctx);
	w7_iqa_notify_init(&ctx->notify);

	KUNIT_EXPECT_EQ(test, 1, irq_can_set_affinity(ctx->virq));
	KUNIT_EXPECT_TRUE(test, irq_can_set_affinity_usr(ctx->virq));
	scoped_guard(raw_spinlock_irqsave, &desc->lock)
		ret = irq_do_set_affinity(data, cpu_online_mask, false);
	KUNIT_EXPECT_EQ(test, 0, ret);
	scoped_guard(raw_spinlock_irqsave, &desc->lock)
		ret = irq_set_affinity_locked(data, cpu_online_mask, false);
	KUNIT_EXPECT_EQ(test, 0, ret);

	KUNIT_EXPECT_EQ(test, 0,
			irq_set_affinity_notifier(ctx->virq,
						  &ctx->notify.notify));
	ctx->notify_registered = true;
	KUNIT_EXPECT_EQ(test, 0, irq_set_affinity(ctx->virq, cpu_online_mask));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(&ctx->notify.done,
							    W7_IQA_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 0, irq_set_affinity_notifier(ctx->virq, NULL));
	ctx->notify_registered = false;
	KUNIT_EXPECT_EQ(test, 0,
			irq_force_affinity(ctx->virq, cpu_online_mask));
	KUNIT_EXPECT_EQ(test, 0,
			__irq_apply_affinity_hint(ctx->virq, cpu_online_mask,
						  true));
	scoped_guard(raw_spinlock_irqsave, &desc->lock) {
		KUNIT_EXPECT_EQ(test, 0, irq_setup_affinity(desc));
	}
	ret = irq_update_affinity_desc(ctx->virq, &ctx->affinity_desc);
	if (IS_ENABLED(CONFIG_GENERIC_IRQ_RESERVATION_MODE))
		KUNIT_EXPECT_EQ(test, -EOPNOTSUPP, ret);
	else
		KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0, irq_set_vcpu_affinity(ctx->virq, NULL));

	KUNIT_EXPECT_TRUE(test, rust_irq_affinity_state_test_observe_all());
	KUNIT_EXPECT_TRUE(test, rust_irq_affinity_state_test_state_clear());
	w7_iqa_case_free(ctx);
}

static noinline_for_stack void
w7_iqa_fail_invoke(struct kunit *test, struct w7_iqa_case *ctx, u32 entry)
{
	struct irq_desc *desc = irq_to_desc(ctx->virq);
	struct irq_data *data = irq_desc_get_irq_data(desc);
	int ret = 0;

	switch (entry) {
	case RUST_IRQ_AFFINITY_ENTRY_CAN_SET:
		ret = irq_can_set_affinity(ctx->virq);
		KUNIT_EXPECT_EQ(test, 0, ret);
		break;
	case RUST_IRQ_AFFINITY_ENTRY_CAN_SET_USR:
		KUNIT_EXPECT_FALSE(test, irq_can_set_affinity_usr(ctx->virq));
		break;
	case RUST_IRQ_AFFINITY_ENTRY_DO_SET:
		scoped_guard(raw_spinlock_irqsave, &desc->lock)
			ret = irq_do_set_affinity(data, cpu_online_mask, false);
		KUNIT_EXPECT_EQ(test, -EINVAL, ret);
		break;
	case RUST_IRQ_AFFINITY_ENTRY_SCHEDULE_NOTIFY:
		scoped_guard(raw_spinlock_irqsave, &desc->lock)
			irq_affinity_schedule_notify_work(desc);
		KUNIT_EXPECT_FALSE(test, flush_work(&ctx->notify.notify.work));
		break;
	case RUST_IRQ_AFFINITY_ENTRY_SET_LOCKED:
		scoped_guard(raw_spinlock_irqsave, &desc->lock)
			ret = irq_set_affinity_locked(data, cpu_online_mask,
						      false);
		KUNIT_EXPECT_EQ(test, -EINVAL, ret);
		break;
	case RUST_IRQ_AFFINITY_ENTRY_UPDATE_DESC:
		KUNIT_EXPECT_EQ(test, -EINVAL,
				irq_update_affinity_desc(ctx->virq,
							 &ctx->affinity_desc));
		break;
	case RUST_IRQ_AFFINITY_ENTRY_SET:
		KUNIT_EXPECT_EQ(test, -EINVAL,
				irq_set_affinity(ctx->virq, cpu_online_mask));
		break;
	case RUST_IRQ_AFFINITY_ENTRY_FORCE:
		KUNIT_EXPECT_EQ(test, -EINVAL,
				irq_force_affinity(ctx->virq, cpu_online_mask));
		break;
	case RUST_IRQ_AFFINITY_ENTRY_APPLY_HINT:
		KUNIT_EXPECT_EQ(test, -EINVAL,
				__irq_apply_affinity_hint(
					ctx->virq, cpu_online_mask, true));
		break;
	case RUST_IRQ_AFFINITY_ENTRY_SET_NOTIFIER:
		KUNIT_EXPECT_EQ(test, -EINVAL,
				irq_set_affinity_notifier(ctx->virq,
							  &ctx->notify.notify));
		break;
	case RUST_IRQ_AFFINITY_ENTRY_SETUP:
		scoped_guard(raw_spinlock_irqsave, &desc->lock)
			ret = irq_setup_affinity(desc);
		KUNIT_EXPECT_EQ(test, -EINVAL, ret);
		break;
	case RUST_IRQ_AFFINITY_ENTRY_VCPU:
		KUNIT_EXPECT_EQ(test, -EINVAL,
				irq_set_vcpu_affinity(ctx->virq, NULL));
		break;
	}
}

static noinline_for_stack void
w7_iqa_retry_entry(struct kunit *test, struct w7_iqa_case *ctx, u32 entry)
{
	struct irq_desc *desc = irq_to_desc(ctx->virq);
	struct irq_data *data = irq_desc_get_irq_data(desc);
	int ret = 0;

	switch (entry) {
	case RUST_IRQ_AFFINITY_ENTRY_CAN_SET:
		ret = irq_can_set_affinity(ctx->virq);
		KUNIT_EXPECT_EQ(test, 1, ret);
		break;
	case RUST_IRQ_AFFINITY_ENTRY_CAN_SET_USR:
		KUNIT_EXPECT_TRUE(test, irq_can_set_affinity_usr(ctx->virq));
		break;
	case RUST_IRQ_AFFINITY_ENTRY_DO_SET:
		scoped_guard(raw_spinlock_irqsave, &desc->lock)
			ret = irq_do_set_affinity(data, cpu_online_mask, false);
		KUNIT_EXPECT_EQ(test, 0, ret);
		break;
	case RUST_IRQ_AFFINITY_ENTRY_SCHEDULE_NOTIFY:
		scoped_guard(raw_spinlock_irqsave, &desc->lock)
			irq_affinity_schedule_notify_work(desc);
		KUNIT_ASSERT_TRUE(test,
				  wait_for_completion_timeout(&ctx->notify.done,
							      W7_IQA_TIMEOUT));
		break;
	case RUST_IRQ_AFFINITY_ENTRY_SET_LOCKED:
		scoped_guard(raw_spinlock_irqsave, &desc->lock)
			ret = irq_set_affinity_locked(data, cpu_online_mask,
						      false);
		KUNIT_EXPECT_EQ(test, 0, ret);
		break;
	case RUST_IRQ_AFFINITY_ENTRY_UPDATE_DESC:
		ret = irq_update_affinity_desc(ctx->virq, &ctx->affinity_desc);
		if (IS_ENABLED(CONFIG_GENERIC_IRQ_RESERVATION_MODE))
			KUNIT_EXPECT_EQ(test, -EOPNOTSUPP, ret);
		else
			KUNIT_EXPECT_EQ(test, 0, ret);
		break;
	case RUST_IRQ_AFFINITY_ENTRY_SET:
		ret = irq_set_affinity(ctx->virq, cpu_online_mask);
		KUNIT_EXPECT_EQ(test, 0, ret);
		break;
	case RUST_IRQ_AFFINITY_ENTRY_FORCE:
		ret = irq_force_affinity(ctx->virq, cpu_online_mask);
		KUNIT_EXPECT_EQ(test, 0, ret);
		break;
	case RUST_IRQ_AFFINITY_ENTRY_APPLY_HINT:
		ret = __irq_apply_affinity_hint(ctx->virq, cpu_online_mask,
						true);
		KUNIT_EXPECT_EQ(test, 0, ret);
		break;
	case RUST_IRQ_AFFINITY_ENTRY_SET_NOTIFIER:
		ret = irq_set_affinity_notifier(ctx->virq, &ctx->notify.notify);
		KUNIT_EXPECT_EQ(test, 0, ret);
		ctx->notify_registered = true;
		break;
	case RUST_IRQ_AFFINITY_ENTRY_SETUP:
		scoped_guard(raw_spinlock_irqsave, &desc->lock)
			ret = irq_setup_affinity(desc);
		KUNIT_EXPECT_EQ(test, 0, ret);
		break;
	case RUST_IRQ_AFFINITY_ENTRY_VCPU:
		ret = irq_set_vcpu_affinity(ctx->virq, NULL);
		KUNIT_EXPECT_EQ(test, 0, ret);
		break;
	}
}

static noinline_for_stack void w7_iqa_failure_case(struct kunit *test,
						   u32 entry, u32 stage)
{
	struct w7_iqa_case *ctx;
	bool active = stage == RUST_IRQ_AFFINITY_STAGE_PROGRESS;

	ctx = w7_iqa_case_alloc("w7-iqaff-failure");
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	w7_iqa_clear_states(ctx);
	cpumask_copy(&ctx->affinity_desc.mask, cpu_online_mask);

	if (entry == RUST_IRQ_AFFINITY_ENTRY_SCHEDULE_NOTIFY ||
	    entry == RUST_IRQ_AFFINITY_ENTRY_SET_NOTIFIER) {
		w7_iqa_notify_init(&ctx->notify);
	}
	if (entry == RUST_IRQ_AFFINITY_ENTRY_SCHEDULE_NOTIFY) {
		KUNIT_ASSERT_EQ(test, 0,
				irq_set_affinity_notifier(ctx->virq,
							  &ctx->notify.notify));
		ctx->notify_registered = true;
	}

	w7_iqa_test_reset();
	rust_irq_affinity_state_test_fail_stage(entry, stage);
	w7_iqa_fail_invoke(test, ctx, entry);

	KUNIT_EXPECT_EQ(test, 1, rust_irq_affinity_state_test_failures());
	KUNIT_EXPECT_GT(test,
			rust_irq_affinity_state_test_count(
				entry, RUST_IRQ_AFFINITY_STAGE_ROLLBACK),
			0);
	KUNIT_EXPECT_EQ(test, 0,
			rust_irq_affinity_state_test_count(
				entry, RUST_IRQ_AFFINITY_STAGE_COMPLETE));
	KUNIT_EXPECT_TRUE(test, rust_irq_affinity_state_test_state_clear());

	w7_iqa_retry_entry(test, ctx, entry);

	KUNIT_EXPECT_GT(test,
			rust_irq_affinity_state_test_count(
				entry, RUST_IRQ_AFFINITY_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_TRUE(test, rust_irq_affinity_state_test_state_clear());
	if (active)
		KUNIT_EXPECT_GT(test,
				rust_irq_affinity_state_test_count(
					entry,
					RUST_IRQ_AFFINITY_STAGE_PROGRESS),
				0);
	w7_iqa_case_free(ctx);
}

static void w7_iqa_test_entry_failures(struct kunit *test)
{
	u32 entry;

	for (entry = 1; entry <= 12; entry++)
		w7_iqa_failure_case(test, entry, RUST_IRQ_AFFINITY_STAGE_ENTRY);
}

static void w7_iqa_test_progress_failures(struct kunit *test)
{
	u32 entry;

	for (entry = 1; entry <= 12; entry++)
		w7_iqa_failure_case(test, entry,
				    RUST_IRQ_AFFINITY_STAGE_PROGRESS);
}

#endif /* CONFIG_RUST_IRQ_AFFINITY_STATE */

/* clang-format off */
static struct kunit_case w7_iqa_test_cases[] = {
	KUNIT_CASE(w7_iqa_test_admission),
	KUNIT_CASE(w7_iqa_test_chip_responses),
	KUNIT_CASE(w7_iqa_test_hint_vcpu_notifier),
	KUNIT_CASE(w7_iqa_test_setup),
	KUNIT_CASE(w7_iqa_test_update_desc),
	KUNIT_CASE(w7_iqa_test_concurrent),
#ifdef CONFIG_RUST_IRQ_AFFINITY_STATE
	KUNIT_CASE(w7_iqa_test_observe_all),
	KUNIT_CASE(w7_iqa_test_entry_failures),
	KUNIT_CASE(w7_iqa_test_progress_failures),
#endif
	{}
};

static struct kunit_suite w7_iqa_test_suite = {
	.name = "irq-affinity-state",
	.test_cases = w7_iqa_test_cases,
};

kunit_test_suite(w7_iqa_test_suite);
