// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/errno.h>
#include <linux/irq.h>
#include <linux/irqdomain.h>
#include <linux/kthread.h>
#include <linux/smp.h>

#include <linux/irq-move-completion-rust.h>

#include "../../kernel/irq/internals.h"

#define IRQ_MOVE_TEST_WORKERS 4
#define IRQ_MOVE_TEST_ITERATIONS 64
#define IRQ_MOVE_TEST_TIMEOUT (10 * HZ)

struct irq_move_public_ctx {
	unsigned int affinity_calls;
	unsigned int mask_calls;
	unsigned int unmask_calls;
	unsigned int force_complete_calls;
	int affinity_result;
};

static int irq_move_test_chip_set_affinity(struct irq_data *data,
					   const struct cpumask *dest,
					   bool force)
{
	struct irq_move_public_ctx *ctx = irq_data_get_irq_chip_data(data);

	irq_data_update_effective_affinity(data, dest);
	ctx->affinity_calls++;
	return ctx->affinity_result;
}

static void irq_move_test_chip_mask(struct irq_data *data)
{
	struct irq_move_public_ctx *ctx = irq_data_get_irq_chip_data(data);

	ctx->mask_calls++;
	irqd_set(data, IRQD_IRQ_MASKED);
}

static void irq_move_test_chip_unmask(struct irq_data *data)
{
	struct irq_move_public_ctx *ctx = irq_data_get_irq_chip_data(data);

	ctx->unmask_calls++;
	irqd_clear(data, IRQD_IRQ_MASKED);
}

static void irq_move_test_chip_force_complete(struct irq_data *data)
{
	struct irq_move_public_ctx *ctx = irq_data_get_irq_chip_data(data);

	ctx->force_complete_calls++;
}

static struct irq_chip irq_move_test_chip = {
	.name = "irq-move-completion-test",
	.irq_set_affinity = irq_move_test_chip_set_affinity,
	.irq_mask = irq_move_test_chip_mask,
	.irq_unmask = irq_move_test_chip_unmask,
	.irq_force_complete_move = irq_move_test_chip_force_complete,
	.flags = IRQCHIP_SKIP_SET_WAKE,
};

static void irq_move_test_public_lifecycle(struct kunit *test)
{
	struct irq_move_public_ctx ctx = {
		.affinity_result = IRQ_SET_MASK_OK_DONE,
	};
	struct irq_desc *desc;
	struct irq_data *data;
	int virq;

	virq = irq_domain_alloc_descs(-1, 1, 0, NUMA_NO_NODE, NULL);
	KUNIT_ASSERT_GE(test, virq, 0);

	desc = irq_to_desc(virq);
	KUNIT_ASSERT_PTR_NE(test, desc, NULL);
	KUNIT_ASSERT_EQ(test, 0, irq_set_chip(virq, &irq_move_test_chip));
	KUNIT_ASSERT_EQ(test, 0, irq_set_chip_data(virq, &ctx));

	data = irq_desc_get_irq_data(desc);
	KUNIT_ASSERT_PTR_NE(test, data, NULL);

	scoped_guard(raw_spinlock_irqsave, &desc->lock) {
		KUNIT_EXPECT_FALSE(test, irq_fixup_move_pending(desc, false));

		irqd_set_move_pending(data);
		cpumask_clear(desc->pending_mask);
		KUNIT_EXPECT_FALSE(test, irq_fixup_move_pending(desc, false));
		KUNIT_EXPECT_FALSE(test, irqd_is_setaffinity_pending(data));

		irqd_set_move_pending(data);
		cpumask_copy(desc->pending_mask, cpu_online_mask);
		KUNIT_EXPECT_TRUE(test, irq_fixup_move_pending(desc, false));
		KUNIT_EXPECT_TRUE(test, irqd_is_setaffinity_pending(data));
		KUNIT_EXPECT_TRUE(test, irq_fixup_move_pending(desc, true));
		KUNIT_EXPECT_FALSE(test, irqd_is_setaffinity_pending(data));

		irqd_set_move_pending(data);
		cpumask_copy(desc->pending_mask, cpu_online_mask);
		irq_move_masked_irq(data);
		KUNIT_EXPECT_FALSE(test, irqd_is_setaffinity_pending(data));
		KUNIT_EXPECT_TRUE(test, cpumask_empty(desc->pending_mask));
		KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.affinity_calls));

		irqd_set_move_pending(data);
		cpumask_copy(desc->pending_mask, cpu_online_mask);
		WRITE_ONCE(ctx.affinity_result, -EBUSY);
		irq_move_masked_irq(data);
		KUNIT_EXPECT_TRUE(test, irqd_is_setaffinity_pending(data));
		KUNIT_EXPECT_TRUE(test, cpumask_intersects(desc->pending_mask,
							   cpu_online_mask));
		KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(ctx.affinity_calls));

		WRITE_ONCE(ctx.affinity_result, IRQ_SET_MASK_OK_DONE);
		irq_move_masked_irq(data);
		KUNIT_EXPECT_FALSE(test, irqd_is_setaffinity_pending(data));
		KUNIT_EXPECT_TRUE(test, cpumask_empty(desc->pending_mask));
		KUNIT_EXPECT_EQ(test, 3U, READ_ONCE(ctx.affinity_calls));

		irqd_clear(data, IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED);
		irqd_set_move_pending(data);
		cpumask_copy(desc->pending_mask, cpu_online_mask);
		__irq_move_irq(data);
		KUNIT_EXPECT_FALSE(test, irqd_is_setaffinity_pending(data));
		KUNIT_EXPECT_TRUE(test, cpumask_empty(desc->pending_mask));
		KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.mask_calls));
		KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.unmask_calls));
		KUNIT_EXPECT_EQ(test, 4U, READ_ONCE(ctx.affinity_calls));

		irqd_set_move_pending(data);
		cpumask_copy(desc->pending_mask, cpu_online_mask);
		irqd_set(data, IRQD_IRQ_MASKED);
		__irq_move_irq(data);
		KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.mask_calls));
		KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.unmask_calls));
		KUNIT_EXPECT_EQ(test, 5U, READ_ONCE(ctx.affinity_calls));

		irqd_set_move_pending(data);
		cpumask_copy(desc->pending_mask, cpu_online_mask);
		irqd_set(data, IRQD_IRQ_DISABLED);
		__irq_move_irq(data);
		KUNIT_EXPECT_TRUE(test, irqd_is_setaffinity_pending(data));
		KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.mask_calls));
		KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.unmask_calls));
		irqd_clear(data, IRQD_IRQ_DISABLED | IRQD_IRQ_MASKED |
					 IRQD_SETAFFINITY_PENDING);

		irq_move_test_chip.flags &= ~IRQCHIP_MOVE_DEFERRED;
		KUNIT_EXPECT_TRUE(test, irq_can_move_in_process_context(data));
		irq_move_test_chip.flags |= IRQCHIP_MOVE_DEFERRED;
		KUNIT_EXPECT_FALSE(test, irq_can_move_in_process_context(data));
		irq_move_test_chip.flags &= ~IRQCHIP_MOVE_DEFERRED;

		irq_force_complete_move(desc);
		KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.force_complete_calls));
	}

	irq_free_descs(virq, 1);
}

#ifdef CONFIG_RUST_IRQ_MOVE_COMPLETION_STATE

static void irq_move_test_reset(struct irq_move_ctx *ctx)
{
	rust_irq_move_test_reset(ctx);
}

static void irq_move_test_pending_fixup_state(struct kunit *test)
{
	struct irq_move_ctx ctx;

	irq_move_test_reset(&ctx);
	KUNIT_EXPECT_FALSE(test, rust_irq_move_test_fixup(&ctx, false));
	KUNIT_EXPECT_EQ(test, 0U, ctx.pending_clear_calls);

	ctx.pending = true;
	KUNIT_EXPECT_FALSE(test, rust_irq_move_test_fixup(&ctx, false));
	KUNIT_EXPECT_FALSE(test, ctx.pending);
	KUNIT_EXPECT_EQ(test, 1U, ctx.pending_clear_calls);

	irq_move_test_reset(&ctx);
	ctx.pending = true;
	ctx.pending_mask_intersects_online = true;
	ctx.pending_mask_empty = false;
	KUNIT_EXPECT_TRUE(test, rust_irq_move_test_fixup(&ctx, false));
	KUNIT_EXPECT_TRUE(test, ctx.pending);

	KUNIT_EXPECT_TRUE(test, rust_irq_move_test_fixup(&ctx, true));
	KUNIT_EXPECT_FALSE(test, ctx.pending);
	KUNIT_EXPECT_EQ(test, 1U, ctx.pending_clear_calls);

	irq_move_test_reset(&ctx);
	ctx.pending = true;
	ctx.pending_mask_intersects_online = true;
	ctx.pending_mask_empty = false;
	rust_irq_move_test_fail_next(
		&ctx, RUST_IRQ_MOVE_COMPLETION_STATE_FAIL_FIXUP_AFTER_CLEAR);
	KUNIT_EXPECT_FALSE(test, rust_irq_move_test_fixup(&ctx, true));
	KUNIT_EXPECT_TRUE(test, ctx.pending);
	KUNIT_EXPECT_EQ(test, 1U, ctx.pending_set_calls);
	KUNIT_EXPECT_EQ(test, 1U, ctx.failure_count);
	KUNIT_EXPECT_TRUE(test, rust_irq_move_test_fixup(&ctx, true));
	KUNIT_EXPECT_FALSE(test, ctx.pending);
}

static void irq_move_test_masked_transition_state(struct kunit *test)
{
	struct irq_move_ctx ctx;

	irq_move_test_reset(&ctx);
	KUNIT_EXPECT_FALSE(test, rust_irq_move_test_masked(&ctx));
	KUNIT_EXPECT_EQ(test, 0U, ctx.lock_checks);

	irq_move_test_reset(&ctx);
	ctx.pending = true;
	ctx.top.per_cpu = true;
	KUNIT_EXPECT_FALSE(test, rust_irq_move_test_masked(&ctx));
	KUNIT_EXPECT_EQ(test, 1U, ctx.per_cpu_warnings);
	KUNIT_EXPECT_FALSE(test, ctx.pending);
	KUNIT_EXPECT_EQ(test, 0U, ctx.lock_checks);

	irq_move_test_reset(&ctx);
	ctx.pending = true;
	KUNIT_EXPECT_FALSE(test, rust_irq_move_test_masked(&ctx));
	KUNIT_EXPECT_EQ(test, 0U, ctx.lock_checks);

	irq_move_test_reset(&ctx);
	ctx.pending = true;
	ctx.pending_mask_empty = false;
	KUNIT_EXPECT_FALSE(test, rust_irq_move_test_masked(&ctx));
	KUNIT_EXPECT_EQ(test, 0U, ctx.lock_checks);
	KUNIT_EXPECT_EQ(test, 0U, ctx.pending_clear_mask_calls);

	irq_move_test_reset(&ctx);
	ctx.pending = true;
	ctx.pending_mask_empty = false;
	ctx.top.chip_affinity = true;
	KUNIT_EXPECT_TRUE(test, rust_irq_move_test_masked(&ctx));
	KUNIT_EXPECT_EQ(test, 1U, ctx.lock_checks);
	KUNIT_EXPECT_EQ(test, 0U, ctx.top.affinity_calls);
	KUNIT_EXPECT_EQ(test, 1U, ctx.pending_clear_mask_calls);
	KUNIT_EXPECT_TRUE(test, ctx.pending_mask_empty);

	irq_move_test_reset(&ctx);
	ctx.pending = true;
	ctx.pending_mask_empty = false;
	ctx.pending_mask_intersects_online = true;
	ctx.top.chip_affinity = true;
	ctx.affinity_result = -EBUSY;
	KUNIT_EXPECT_FALSE(test, rust_irq_move_test_masked(&ctx));
	KUNIT_EXPECT_TRUE(test, ctx.pending);
	KUNIT_EXPECT_EQ(test, 1U, ctx.top.affinity_calls);
	KUNIT_EXPECT_EQ(test, 0U, ctx.pending_clear_mask_calls);

	ctx.affinity_result = 0;
	KUNIT_EXPECT_TRUE(test, rust_irq_move_test_masked(&ctx));
	KUNIT_EXPECT_FALSE(test, ctx.pending);
	KUNIT_EXPECT_EQ(test, 2U, ctx.top.affinity_calls);
	KUNIT_EXPECT_EQ(test, 1U, ctx.pending_clear_mask_calls);
	KUNIT_EXPECT_EQ(test, RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_AFFINITY,
			ctx.event_order[0]);
	KUNIT_EXPECT_EQ(test, RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_AFFINITY,
			ctx.event_order[1]);
	KUNIT_EXPECT_EQ(test, RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_CLEAR_MASK,
			ctx.event_order[2]);

	irq_move_test_reset(&ctx);
	ctx.pending = true;
	ctx.pending_mask_empty = false;
	ctx.pending_mask_intersects_online = true;
	ctx.top.chip_affinity = true;
	ctx.affinity_result = -EINVAL;
	KUNIT_EXPECT_TRUE(test, rust_irq_move_test_masked(&ctx));
	KUNIT_EXPECT_FALSE(test, ctx.pending);
	KUNIT_EXPECT_TRUE(test, ctx.pending_mask_empty);
}

static void irq_move_test_active_hierarchy_state(struct kunit *test)
{
	struct irq_move_ctx ctx;

	irq_move_test_reset(&ctx);
	ctx.pending = true;
	ctx.top.disabled = true;
	KUNIT_EXPECT_FALSE(test, rust_irq_move_test_active(&ctx));
	KUNIT_EXPECT_TRUE(test, ctx.pending);
	KUNIT_EXPECT_EQ(test, 0U, ctx.top.mask_calls);
	KUNIT_EXPECT_EQ(test, 0U, ctx.top.unmask_calls);

	irq_move_test_reset(&ctx);
	ctx.pending = true;
	ctx.pending_mask_empty = false;
	ctx.pending_mask_intersects_online = true;
	ctx.top.masked = true;
	ctx.top.chip_affinity = true;
	KUNIT_EXPECT_TRUE(test, rust_irq_move_test_active(&ctx));
	KUNIT_EXPECT_EQ(test, 0U, ctx.top.mask_calls);
	KUNIT_EXPECT_EQ(test, 0U, ctx.top.unmask_calls);
	KUNIT_EXPECT_EQ(test, 1U, ctx.top.affinity_calls);

	irq_move_test_reset(&ctx);
	ctx.pending = true;
	ctx.pending_mask_empty = false;
	ctx.pending_mask_intersects_online = true;
	ctx.top.chip_affinity = true;
	KUNIT_EXPECT_TRUE(test, rust_irq_move_test_active(&ctx));
	KUNIT_EXPECT_EQ(test, 1U, ctx.top.mask_calls);
	KUNIT_EXPECT_EQ(test, 1U, ctx.top.unmask_calls);
	KUNIT_EXPECT_EQ(test, RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_MASK,
			ctx.event_order[0]);
	KUNIT_EXPECT_EQ(test, RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_AFFINITY,
			ctx.event_order[1]);
	KUNIT_EXPECT_EQ(test, RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_CLEAR_MASK,
			ctx.event_order[2]);
	KUNIT_EXPECT_EQ(test, RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_UNMASK,
			ctx.event_order[3]);

	irq_move_test_reset(&ctx);
	KUNIT_EXPECT_FALSE(test, rust_irq_move_test_can_move(&ctx));
	ctx.top.can_move = true;
	KUNIT_EXPECT_TRUE(test, rust_irq_move_test_can_move(&ctx));

	irq_move_test_reset(&ctx);
	ctx.top.parent = &ctx.parent;
	ctx.parent.parent = &ctx.grandparent;
	ctx.grandparent.chip_force_complete = true;
	rust_irq_move_test_force_complete(&ctx);
	KUNIT_EXPECT_EQ(test, 0U, ctx.top.force_complete_calls);
	KUNIT_EXPECT_EQ(test, 0U, ctx.parent.force_complete_calls);
	KUNIT_EXPECT_EQ(test, 1U, ctx.grandparent.force_complete_calls);

	ctx.top.chip_force_complete = true;
	rust_irq_move_test_force_complete(&ctx);
	KUNIT_EXPECT_EQ(test, 1U, ctx.top.force_complete_calls);
	KUNIT_EXPECT_EQ(test, 1U, ctx.grandparent.force_complete_calls);
}

static void irq_move_test_failure_rollback(struct kunit *test)
{
	struct irq_move_ctx ctx;

	irq_move_test_reset(&ctx);
	ctx.pending = true;
	ctx.pending_mask_empty = false;
	ctx.pending_mask_intersects_online = true;
	ctx.top.chip_affinity = true;
	rust_irq_move_test_fail_next(
		&ctx, RUST_IRQ_MOVE_COMPLETION_STATE_FAIL_MASKED_AFTER_CLEAR);
	KUNIT_EXPECT_FALSE(test, rust_irq_move_test_masked(&ctx));
	KUNIT_EXPECT_TRUE(test, ctx.pending);
	KUNIT_EXPECT_EQ(test, 0U, ctx.lock_checks);
	KUNIT_EXPECT_EQ(test, 0U, ctx.top.affinity_calls);
	KUNIT_EXPECT_EQ(test, 1U, ctx.failure_count);
	KUNIT_EXPECT_TRUE(test, rust_irq_move_test_masked(&ctx));
	KUNIT_EXPECT_FALSE(test, ctx.pending);

	irq_move_test_reset(&ctx);
	ctx.pending = true;
	ctx.pending_mask_empty = false;
	ctx.pending_mask_intersects_online = true;
	ctx.top.chip_affinity = true;
	rust_irq_move_test_fail_next(
		&ctx, RUST_IRQ_MOVE_COMPLETION_STATE_FAIL_ACTIVE_AFTER_MASK);
	KUNIT_EXPECT_FALSE(test, rust_irq_move_test_active(&ctx));
	KUNIT_EXPECT_TRUE(test, ctx.pending);
	KUNIT_EXPECT_EQ(test, 1U, ctx.top.mask_calls);
	KUNIT_EXPECT_EQ(test, 1U, ctx.top.unmask_calls);
	KUNIT_EXPECT_EQ(test, 0U, ctx.top.affinity_calls);
	KUNIT_EXPECT_EQ(test, 1U, ctx.failure_count);
	KUNIT_EXPECT_TRUE(test, rust_irq_move_test_active(&ctx));
	KUNIT_EXPECT_FALSE(test, ctx.pending);
	KUNIT_EXPECT_EQ(test, 2U, ctx.top.mask_calls);
	KUNIT_EXPECT_EQ(test, 2U, ctx.top.unmask_calls);
}

struct irq_move_test_worker {
	struct irq_move_test_workers *workers;
	struct irq_move_ctx ctx;
	struct completion started;
	struct completion done;
	unsigned int index;
	int result;
};

struct irq_move_test_workers {
	struct completion gate;
	struct irq_move_test_worker workers[IRQ_MOVE_TEST_WORKERS];
	struct task_struct *tasks[IRQ_MOVE_TEST_WORKERS];
};

static const char *const irq_move_test_worker_names[IRQ_MOVE_TEST_WORKERS] = {
	"irq-move-completion-worker-0",
	"irq-move-completion-worker-1",
	"irq-move-completion-worker-2",
	"irq-move-completion-worker-3",
};

static int irq_move_test_worker_fn(void *data)
{
	struct irq_move_test_worker *worker = data;
	struct irq_move_test_workers *workers = worker->workers;
	struct irq_move_ctx *ctx = &worker->ctx;
	unsigned int iteration;

	complete(&worker->started);
	wait_for_completion(&workers->gate);

	for (iteration = 0; iteration < IRQ_MOVE_TEST_ITERATIONS; iteration++) {
		irq_move_test_reset(ctx);
		ctx->pending = true;
		ctx->pending_mask_empty = false;
		ctx->pending_mask_intersects_online = true;
		ctx->top.chip_affinity = true;
		ctx->affinity_result = -EBUSY;
		if (rust_irq_move_test_masked(ctx) || !ctx->pending ||
		    ctx->pending_mask_empty) {
			worker->result = -EIO;
			break;
		}

		ctx->affinity_result = 0;
		if (!rust_irq_move_test_masked(ctx) || ctx->pending ||
		    !ctx->pending_mask_empty || ctx->top.affinity_calls != 2) {
			worker->result = -EIO;
			break;
		}

		irq_move_test_reset(ctx);
		ctx->pending = true;
		ctx->pending_mask_empty = false;
		ctx->pending_mask_intersects_online = true;
		ctx->top.chip_affinity = true;
		if (!rust_irq_move_test_active(ctx) || ctx->pending ||
		    ctx->top.mask_calls != 1 || ctx->top.unmask_calls != 1) {
			worker->result = -EIO;
			break;
		}
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void irq_move_test_stop_workers(void *data)
{
	struct irq_move_test_workers *workers = data;
	unsigned int index;

	complete_all(&workers->gate);
	for (index = 0; index < IRQ_MOVE_TEST_WORKERS; index++) {
		struct task_struct *task = workers->tasks[index];

		if (!task)
			continue;
		kthread_stop(task);
		workers->tasks[index] = NULL;
	}
}

static void irq_move_test_concurrent_four_workers(struct kunit *test)
{
	struct irq_move_test_workers *workers;
	struct task_struct *task;
	unsigned int index;
	int ret;

	if (num_online_cpus() < IRQ_MOVE_TEST_WORKERS) {
		kunit_skip(
			test,
			"four-worker IRQ move completion requires four CPUs");
		return;
	}

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	init_completion(&workers->gate);

	ret = kunit_add_action_or_reset(test, irq_move_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	for (index = 0; index < IRQ_MOVE_TEST_WORKERS; index++) {
		struct irq_move_test_worker *worker = &workers->workers[index];
		unsigned int cpu = index % num_online_cpus();

		init_completion(&worker->started);
		init_completion(&worker->done);
		worker->workers = workers;
		worker->index = index;
		worker->result = 0;
		task = kthread_create_on_cpu(irq_move_test_worker_fn, worker,
					     cpu,
					     irq_move_test_worker_names[index]);
		KUNIT_ASSERT_FALSE(test, IS_ERR(task));
		workers->tasks[index] = task;
		wake_up_process(task);
	}

	for (index = 0; index < IRQ_MOVE_TEST_WORKERS; index++)
		KUNIT_EXPECT_TRUE(test,
				  wait_for_completion_timeout(
					  &workers->workers[index].started,
					  IRQ_MOVE_TEST_TIMEOUT));

	complete_all(&workers->gate);

	for (index = 0; index < IRQ_MOVE_TEST_WORKERS; index++) {
		struct irq_move_test_worker *worker = &workers->workers[index];
		struct task_struct *worker_task = workers->tasks[index];

		ret = wait_for_completion_timeout(&worker->done,
						  IRQ_MOVE_TEST_TIMEOUT);
		KUNIT_ASSERT_TRUE(test, ret);
		KUNIT_EXPECT_EQ(test, 0, READ_ONCE(worker->result));
		kthread_stop(worker_task);
		workers->tasks[index] = NULL;
	}
}

#endif /* CONFIG_RUST_IRQ_MOVE_COMPLETION_STATE */

static struct kunit_case irq_move_completion_state_test_cases[] = {
	KUNIT_CASE(irq_move_test_public_lifecycle),
#ifdef CONFIG_RUST_IRQ_MOVE_COMPLETION_STATE
	KUNIT_CASE(irq_move_test_pending_fixup_state),
	KUNIT_CASE(irq_move_test_masked_transition_state),
	KUNIT_CASE(irq_move_test_active_hierarchy_state),
	KUNIT_CASE(irq_move_test_failure_rollback),
	KUNIT_CASE(irq_move_test_concurrent_four_workers),
#endif
	{}
};

static struct kunit_suite irq_move_completion_state_test_suite = {
	.name = "irq-move-completion-state",
	.test_cases = irq_move_completion_state_test_cases,
};

kunit_test_suite(irq_move_completion_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for native IRQ move completion state");
MODULE_LICENSE("GPL");
