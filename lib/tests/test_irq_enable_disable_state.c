// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/irq.h>
#include <linux/irqdomain.h>
#include <linux/kthread.h>
#include <linux/smp.h>

#include <linux/irq-enable-disable-rust.h>

#include "../../kernel/irq/internals.h"

#define IRQ_ENABLE_TEST_WORKERS 4
#define IRQ_ENABLE_TEST_ITERATIONS 64
#define IRQ_ENABLE_TEST_TIMEOUT (10 * HZ)

struct irq_enable_test_chip_ctx {
	unsigned int disable_calls;
	unsigned int startup_calls;
	unsigned int enable_calls;
};

static void irq_enable_test_chip_disable(struct irq_data *data)
{
	struct irq_enable_test_chip_ctx *ctx =
		irq_data_get_irq_chip_data(data);

	ctx->disable_calls++;
}

static unsigned int irq_enable_test_chip_startup(struct irq_data *data)
{
	struct irq_enable_test_chip_ctx *ctx =
		irq_data_get_irq_chip_data(data);

	ctx->startup_calls++;
	return 0;
}

static void irq_enable_test_chip_enable(struct irq_data *data)
{
	struct irq_enable_test_chip_ctx *ctx =
		irq_data_get_irq_chip_data(data);

	ctx->enable_calls++;
}

static struct irq_chip irq_enable_test_chip = {
	.name = "irq-enable-disable-test",
	.irq_disable = irq_enable_test_chip_disable,
	.irq_startup = irq_enable_test_chip_startup,
	.irq_enable = irq_enable_test_chip_enable,
	.flags = IRQCHIP_SKIP_SET_WAKE,
};

static void irq_enable_test_public_lifecycle(struct kunit *test)
{
	struct irq_enable_test_chip_ctx ctx = {};
	struct irq_desc *desc;
	int virq;

	virq = irq_domain_alloc_descs(-1, 1, 0, NUMA_NO_NODE, NULL);
	KUNIT_ASSERT_GE(test, virq, 0);

	desc = irq_to_desc(virq);
	KUNIT_ASSERT_PTR_NE(test, desc, NULL);
	KUNIT_ASSERT_EQ(test, 0, irq_set_chip(virq, &irq_enable_test_chip));
	KUNIT_ASSERT_EQ(test, 0, irq_set_chip_data(virq, &ctx));

	scoped_guard(raw_spinlock_irqsave, &desc->lock) {
		KUNIT_ASSERT_EQ(test, 0,
				irq_activate_and_startup(desc, false));
		WRITE_ONCE(ctx.disable_calls, 0);
		WRITE_ONCE(ctx.startup_calls, 0);
		WRITE_ONCE(ctx.enable_calls, 0);
	}

	disable_irq_nosync(virq);
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(desc->depth));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.disable_calls));

	disable_irq(virq);
	KUNIT_EXPECT_EQ(test, 2, READ_ONCE(desc->depth));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.disable_calls));

	enable_irq(virq);
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(desc->depth));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.enable_calls));

	enable_irq(virq);
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(desc->depth));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.enable_calls));
	KUNIT_EXPECT_FALSE(test, irq_settings_can_probe(desc));

	KUNIT_EXPECT_TRUE(test, disable_hardirq(virq));
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(desc->depth));
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(ctx.disable_calls));

	enable_nmi(virq);
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(desc->depth));
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(ctx.enable_calls));

	disable_nmi_nosync(virq);
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(desc->depth));
	KUNIT_EXPECT_EQ(test, 3U, READ_ONCE(ctx.disable_calls));

	enable_irq(virq);
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(desc->depth));
	KUNIT_EXPECT_EQ(test, 3U, READ_ONCE(ctx.enable_calls));

	irq_free_descs(virq, 1);
}

#ifdef CONFIG_RUST_IRQ_ENABLE_DISABLE_STATE

static void irq_enable_test_reset_context(struct irq_enable_ctx *ctx,
					  int depth, unsigned int istate,
					  bool noprobe, bool desc_present,
					  bool chip_present)
{
	rust_irq_enable_test_reset(ctx, depth, istate, noprobe,
				   desc_present, chip_present);
}

static void irq_enable_test_depth_transition_state(struct kunit *test)
{
	struct irq_enable_ctx ctx;

	irq_enable_test_reset_context(&ctx, 0, 0, false, true, true);

	KUNIT_EXPECT_TRUE(test, rust_irq_enable_test_disable_nosync(&ctx));
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.disable_calls));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.sync_calls));

	KUNIT_EXPECT_TRUE(test, rust_irq_enable_test_disable_nosync(&ctx));
	KUNIT_EXPECT_EQ(test, 2, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.disable_calls));

	KUNIT_EXPECT_TRUE(test, rust_irq_enable_test_enable(&ctx));
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.startup_calls));

	KUNIT_EXPECT_TRUE(test, rust_irq_enable_test_enable(&ctx));
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.startup_calls));
	KUNIT_EXPECT_TRUE(test, READ_ONCE(ctx.noprobe));

	rust_irq_enable_test_locked_disable(&ctx);
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(ctx.disable_calls));
	rust_irq_enable_test_locked_enable(&ctx);
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(ctx.startup_calls));

	irq_enable_test_reset_context(&ctx, 1, 0, false, false, true);
	KUNIT_EXPECT_FALSE(test, rust_irq_enable_test_disable_nosync(&ctx));
	KUNIT_EXPECT_FALSE(test, rust_irq_enable_test_enable(&ctx));
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.disable_calls));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.startup_calls));

	irq_enable_test_reset_context(&ctx, 1, 0, false, true, false);
	KUNIT_EXPECT_FALSE(test, rust_irq_enable_test_enable(&ctx));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			ctx.warn_calls
				[RUST_IRQ_ENABLE_DISABLE_STATE_WARN_NO_CHIP]));
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_FALSE(test, READ_ONCE(ctx.noprobe));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.startup_calls));

	irq_enable_test_reset_context(&ctx, 0, 0, false, true, true);
	KUNIT_EXPECT_TRUE(test, rust_irq_enable_test_enable(&ctx));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			ctx.warn_calls
				[RUST_IRQ_ENABLE_DISABLE_STATE_WARN_UNBALANCED]));
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.startup_calls));

	irq_enable_test_reset_context(
		&ctx, 1, RUST_IRQ_ENABLE_DISABLE_STATE_IRQS_SUSPENDED,
		false, true, true);
	KUNIT_EXPECT_TRUE(test, rust_irq_enable_test_enable(&ctx));
	KUNIT_EXPECT_EQ(
		test, 1U,
		READ_ONCE(
			ctx.warn_calls
				[RUST_IRQ_ENABLE_DISABLE_STATE_WARN_UNBALANCED]));
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_FALSE(test, READ_ONCE(ctx.noprobe));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.startup_calls));
}

static void irq_enable_test_synchronization_state(struct kunit *test)
{
	struct irq_enable_ctx ctx;

	irq_enable_test_reset_context(&ctx, 0, 0, false, true, true);
	KUNIT_EXPECT_TRUE(test, rust_irq_enable_test_disable(&ctx, false));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.might_sleep_calls));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.disable_calls));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.sync_calls));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.hard_sync_calls));
	KUNIT_EXPECT_EQ(
		test,
		RUST_IRQ_ENABLE_DISABLE_STATE_EVENT_SYNC_IRQ,
		READ_ONCE(ctx.event_order[0]));

	irq_enable_test_reset_context(&ctx, 0, 0, false, true, true);
	KUNIT_EXPECT_TRUE(test, rust_irq_enable_test_disable(&ctx, true));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.might_sleep_calls));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.disable_calls));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.sync_calls));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.hard_sync_calls));
	KUNIT_EXPECT_EQ(
		test,
		RUST_IRQ_ENABLE_DISABLE_STATE_EVENT_SYNC_HARDIRQ,
		READ_ONCE(ctx.event_order[0]));

	irq_enable_test_reset_context(&ctx, 0, 0, false, false, true);
	KUNIT_EXPECT_FALSE(test, rust_irq_enable_test_disable(&ctx, false));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.might_sleep_calls));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.disable_calls));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.sync_calls));
}

static void irq_enable_test_nmi_alias_state(struct kunit *test)
{
	struct irq_enable_ctx ctx;

	irq_enable_test_reset_context(&ctx, 0, 0, false, true, true);
	rust_irq_enable_test_nmi_nosync(&ctx);
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.disable_calls));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.sync_calls));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.might_sleep_calls));

	rust_irq_enable_test_nmi(&ctx);
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.startup_calls));
	KUNIT_EXPECT_TRUE(test, READ_ONCE(ctx.noprobe));
}

static void irq_enable_test_failure_rollback(struct kunit *test)
{
	struct irq_enable_ctx ctx;

	irq_enable_test_reset_context(&ctx, 0, 0, false, true, true);
	rust_irq_enable_test_fail_next(
		&ctx,
		RUST_IRQ_ENABLE_DISABLE_STATE_FAIL_DISABLE_AFTER_DEPTH_SET);
	KUNIT_EXPECT_FALSE(test, rust_irq_enable_test_disable_nosync(&ctx));
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.disable_calls));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.failure_count));
	KUNIT_EXPECT_TRUE(test, rust_irq_enable_test_disable_nosync(&ctx));
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.disable_calls));

	irq_enable_test_reset_context(&ctx, 1, 0, false, true, true);
	rust_irq_enable_test_fail_next(
		&ctx,
		RUST_IRQ_ENABLE_DISABLE_STATE_FAIL_ENABLE_AFTER_NOPROBE);
	KUNIT_EXPECT_FALSE(test, rust_irq_enable_test_enable(&ctx));
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_FALSE(test, READ_ONCE(ctx.noprobe));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx.startup_calls));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.failure_count));
	KUNIT_EXPECT_TRUE(test, rust_irq_enable_test_enable(&ctx));
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_TRUE(test, READ_ONCE(ctx.noprobe));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.startup_calls));

	irq_enable_test_reset_context(&ctx, 3, 0, true, true, true);
	rust_irq_enable_test_fail_next(
		&ctx,
		RUST_IRQ_ENABLE_DISABLE_STATE_FAIL_ENABLE_AFTER_DEPTH_DECREMENT);
	KUNIT_EXPECT_FALSE(test, rust_irq_enable_test_enable(&ctx));
	KUNIT_EXPECT_EQ(test, 3, READ_ONCE(ctx.depth));
	KUNIT_EXPECT_TRUE(test, READ_ONCE(ctx.noprobe));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx.failure_count));
	KUNIT_EXPECT_TRUE(test, rust_irq_enable_test_enable(&ctx));
	KUNIT_EXPECT_EQ(test, 2, READ_ONCE(ctx.depth));
}

struct irq_enable_test_worker {
	struct irq_enable_test_workers *workers;
	struct completion started;
	struct completion done;
	unsigned int index;
	int virq;
};

struct irq_enable_test_workers {
	struct completion gate;
	struct irq_enable_test_chip_ctx contexts[IRQ_ENABLE_TEST_WORKERS];
	struct irq_enable_test_worker
		workers[IRQ_ENABLE_TEST_WORKERS];
	struct task_struct *tasks[IRQ_ENABLE_TEST_WORKERS];
	int virqs[IRQ_ENABLE_TEST_WORKERS];
};

static const char *const
	irq_enable_test_worker_names[IRQ_ENABLE_TEST_WORKERS] = {
		"irq-enable-disable-worker-0",
		"irq-enable-disable-worker-1",
		"irq-enable-disable-worker-2",
		"irq-enable-disable-worker-3",
	};

static int irq_enable_test_worker_fn(void *data)
{
	struct irq_enable_test_worker *worker = data;
	struct irq_enable_test_workers *workers = worker->workers;
	unsigned int iteration;

	complete(&worker->started);
	wait_for_completion(&workers->gate);

	for (iteration = 0; iteration < IRQ_ENABLE_TEST_ITERATIONS;
	     iteration++) {
		disable_irq_nosync(worker->virq);
		disable_irq(worker->virq);
		enable_irq(worker->virq);
		enable_irq(worker->virq);
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void irq_enable_test_stop_workers(void *data)
{
	struct irq_enable_test_workers *workers = data;
	unsigned int index;

	complete_all(&workers->gate);

	for (index = 0; index < IRQ_ENABLE_TEST_WORKERS; index++) {
		struct task_struct *task = workers->tasks[index];

		if (!task)
			continue;
		kthread_stop(task);
		workers->tasks[index] = NULL;
	}
}

static void irq_enable_test_concurrent_four_workers(struct kunit *test)
{
	struct irq_enable_test_workers *workers;
	struct task_struct *task;
	unsigned int index;
	int ret;

	if (num_online_cpus() < IRQ_ENABLE_TEST_WORKERS) {
		kunit_skip(test, "four-worker IRQ enable/disable requires four CPUs");
		return;
	}

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	init_completion(&workers->gate);

	for (index = 0; index < IRQ_ENABLE_TEST_WORKERS; index++) {
		struct irq_enable_test_chip_ctx *ctx = &workers->contexts[index];
		struct irq_desc *desc;
		int virq;

		virq = irq_domain_alloc_descs(-1, 1, 0, NUMA_NO_NODE, NULL);
		KUNIT_ASSERT_GE(test, virq, 0);
		desc = irq_to_desc(virq);
		KUNIT_ASSERT_PTR_NE(test, desc, NULL);
		KUNIT_ASSERT_EQ(test, 0,
				irq_set_chip(virq, &irq_enable_test_chip));
		KUNIT_ASSERT_EQ(test, 0, irq_set_chip_data(virq, ctx));

		scoped_guard(raw_spinlock_irqsave, &desc->lock) {
			KUNIT_ASSERT_EQ(test, 0,
					irq_activate_and_startup(desc, false));
			WRITE_ONCE(ctx->disable_calls, 0);
			WRITE_ONCE(ctx->startup_calls, 0);
			WRITE_ONCE(ctx->enable_calls, 0);
		}

		workers->virqs[index] = virq;
		workers->workers[index].virq = virq;
	}

	ret = kunit_add_action_or_reset(test, irq_enable_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	for (index = 0; index < IRQ_ENABLE_TEST_WORKERS; index++) {
		struct irq_enable_test_worker *worker =
			&workers->workers[index];
		unsigned int cpu = index % num_online_cpus();

		init_completion(&worker->started);
		init_completion(&worker->done);
		worker->workers = workers;
		worker->index = index;
		task = kthread_create_on_cpu(
			irq_enable_test_worker_fn, worker, cpu,
			irq_enable_test_worker_names[index]);
		KUNIT_ASSERT_FALSE(test, IS_ERR(task));
		workers->tasks[index] = task;
		wake_up_process(task);
	}

	for (index = 0; index < IRQ_ENABLE_TEST_WORKERS; index++)
		KUNIT_EXPECT_TRUE(test,
				  wait_for_completion_timeout(
					  &workers->workers[index].started,
					  IRQ_ENABLE_TEST_TIMEOUT));

	complete_all(&workers->gate);

	for (index = 0; index < IRQ_ENABLE_TEST_WORKERS; index++) {
		struct irq_enable_test_chip_ctx *ctx = &workers->contexts[index];
		struct irq_desc *desc = irq_to_desc(workers->virqs[index]);
		struct task_struct *task = workers->tasks[index];

		ret = wait_for_completion_timeout(
			&workers->workers[index].done,
			IRQ_ENABLE_TEST_TIMEOUT);
		KUNIT_ASSERT_TRUE(test, ret);
		KUNIT_EXPECT_EQ(test, IRQ_ENABLE_TEST_ITERATIONS,
				READ_ONCE(ctx->disable_calls));
		KUNIT_EXPECT_EQ(test, IRQ_ENABLE_TEST_ITERATIONS,
				READ_ONCE(ctx->enable_calls));
		KUNIT_EXPECT_EQ(test, 0, READ_ONCE(desc->depth));
		KUNIT_EXPECT_FALSE(test, irq_settings_can_probe(desc));

		kthread_stop(task);
		workers->tasks[index] = NULL;
	}

	for (index = 0; index < IRQ_ENABLE_TEST_WORKERS; index++)
		irq_free_descs(workers->virqs[index], 1);
}

#endif /* CONFIG_RUST_IRQ_ENABLE_DISABLE_STATE */

static struct kunit_case irq_enable_disable_state_test_cases[] = {
	KUNIT_CASE(irq_enable_test_public_lifecycle),
#ifdef CONFIG_RUST_IRQ_ENABLE_DISABLE_STATE
	KUNIT_CASE(irq_enable_test_depth_transition_state),
	KUNIT_CASE(irq_enable_test_synchronization_state),
	KUNIT_CASE(irq_enable_test_nmi_alias_state),
	KUNIT_CASE(irq_enable_test_failure_rollback),
	KUNIT_CASE(irq_enable_test_concurrent_four_workers),
#endif
	{}
};

static struct kunit_suite irq_enable_disable_state_test_suite = {
	.name = "irq-enable-disable-state",
	.test_cases = irq_enable_disable_state_test_cases,
};

kunit_test_suite(irq_enable_disable_state_test_suite);
