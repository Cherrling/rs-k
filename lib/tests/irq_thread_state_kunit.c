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
#include <linux/kthread.h>
#include <linux/numa.h>
#include <linux/sched.h>
#include <linux/slab.h>

#include <linux/irq-thread-state-rust.h>

#include "../../kernel/irq/internals.h"

#define W7_ITH_TIMEOUT (5 * HZ)
#define W7_ITH_WORKERS 4
#define W7_ITH_ITERATIONS 4

struct w7_ith_chip {
	struct irq_chip chip;
	atomic_t unmask_calls;
};

struct w7_ith_ctx {
	struct w7_ith_chip *chip;
	struct completion done;
	irqreturn_t primary_result;
	atomic_t primary_calls;
	atomic_t thread_calls;
	bool primary_irqs_disabled;
	bool primary_in_softirq;
	bool thread_irqs_disabled;
	bool thread_in_softirq;
};

struct w7_ith_case {
	struct w7_ith_chip chip;
	struct w7_ith_ctx ctx;
	unsigned int virq;
};

static struct w7_ith_chip *w7_ith_chip_from_data(struct irq_data *data)
{
	return container_of(data->chip, struct w7_ith_chip, chip);
}

static void w7_ith_noop(struct irq_data *data)
{
}

static unsigned int w7_ith_startup(struct irq_data *data)
{
	return 0;
}

static void w7_ith_mask(struct irq_data *data)
{
}

static void w7_ith_unmask(struct irq_data *data)
{
	struct w7_ith_chip *ctx = w7_ith_chip_from_data(data);

	atomic_inc(&ctx->unmask_calls);
}

static int w7_ith_set_affinity(struct irq_data *data,
			       const struct cpumask *mask, bool force)
{
	irq_data_update_effective_affinity(data, mask);
	return 0;
}

static void w7_ith_chip_init(struct w7_ith_chip *chip)
{
	memset(chip, 0, sizeof(*chip));
	chip->chip.name = "w7-ithread-chip";
	chip->chip.irq_startup = w7_ith_startup;
	chip->chip.irq_shutdown = w7_ith_noop;
	chip->chip.irq_enable = w7_ith_noop;
	chip->chip.irq_disable = w7_ith_noop;
	chip->chip.irq_ack = w7_ith_noop;
	chip->chip.irq_mask = w7_ith_mask;
	chip->chip.irq_unmask = w7_ith_unmask;
	chip->chip.irq_set_affinity = w7_ith_set_affinity;
	chip->chip.flags = IRQCHIP_SKIP_SET_WAKE;
	atomic_set(&chip->unmask_calls, 0);
}

static irqreturn_t w7_ith_primary(int irq, void *data)
{
	struct w7_ith_ctx *ctx = data;

	atomic_inc(&ctx->primary_calls);
	ctx->primary_irqs_disabled = irqs_disabled();
	ctx->primary_in_softirq = !!in_softirq();
	return ctx->primary_result;
}

static irqreturn_t w7_ith_thread(int irq, void *data)
{
	struct w7_ith_ctx *ctx = data;

	atomic_inc(&ctx->thread_calls);
	ctx->thread_irqs_disabled = irqs_disabled();
	ctx->thread_in_softirq = !!in_softirq();
	complete(&ctx->done);
	return IRQ_HANDLED;
}

static void w7_ith_ctx_init(struct w7_ith_ctx *ctx, struct w7_ith_chip *chip)
{
	memset(ctx, 0, sizeof(*ctx));
	ctx->chip = chip;
	ctx->primary_result = IRQ_HANDLED;
	init_completion(&ctx->done);
	atomic_set(&ctx->primary_calls, 0);
	atomic_set(&ctx->thread_calls, 0);
	ctx->primary_irqs_disabled = false;
	ctx->primary_in_softirq = false;
	ctx->thread_irqs_disabled = false;
	ctx->thread_in_softirq = false;
}

static struct w7_ith_case *w7_ith_case_alloc(const char *name)
{
	struct w7_ith_case *ctx;
	struct irq_desc *desc;
	struct irq_data *data;

	(void)name;
	ctx = kzalloc_obj(*ctx);
	if (!ctx)
		return NULL;

	w7_ith_chip_init(&ctx->chip);
	w7_ith_ctx_init(&ctx->ctx, &ctx->chip);
	ctx->virq = irq_domain_alloc_descs(-1, 1, 0, NUMA_NO_NODE, NULL);
	if ((int)ctx->virq < 0) {
		kfree(ctx);
		return NULL;
	}

	desc = irq_to_desc(ctx->virq);
	if (!desc) {
		irq_free_desc(ctx->virq);
		kfree(ctx);
		return NULL;
	}
	irq_settings_clr_norequest(desc);
	irq_settings_set_no_debug(desc);
	irq_set_chip_and_handler(ctx->virq, &ctx->chip.chip, handle_simple_irq);
	data = irq_desc_get_irq_data(desc);
	irq_data_update_affinity(data, cpu_online_mask);
	irq_data_update_effective_affinity(data, cpu_online_mask);
	return ctx;
}

static void w7_ith_case_free(struct w7_ith_case *ctx)
{
	if (!ctx)
		return;
	irq_free_desc(ctx->virq);
	kfree(ctx);
}

static void w7_ith_mark_masked(struct w7_ith_case *ctx)
{
	struct irq_desc *desc = irq_to_desc(ctx->virq);

	irqd_set(&desc->irq_data, IRQD_IRQ_MASKED);
}

static bool w7_ith_wait_threads_inactive(struct irq_desc *desc)
{
	unsigned long timeout = jiffies + W7_ITH_TIMEOUT;

	while (time_before(jiffies, timeout)) {
		if (!atomic_read(&desc->threads_active))
			return true;
		cond_resched();
	}
	return false;
}

static void w7_ith_test_oneshot(struct kunit *test)
{
	struct w7_ith_case *ctx;
	struct irq_desc *desc;
	int ret;

	ctx = w7_ith_case_alloc("w7-ithread-oneshot");
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	desc = irq_to_desc(ctx->virq);
	KUNIT_ASSERT_PTR_NE(test, desc, NULL);

	ret = request_threaded_irq(ctx->virq, NULL, w7_ith_thread, IRQF_ONESHOT,
				   "w7-ithread-oneshot", &ctx->ctx);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_ASSERT_PTR_NE(test, desc->action, NULL);
	KUNIT_ASSERT_PTR_NE(test, desc->action->thread, NULL);
	KUNIT_EXPECT_NOT_NULL(test, desc->action->handler);
	KUNIT_EXPECT_EQ(test, 1UL, desc->action->thread_mask);

	w7_ith_mark_masked(ctx);
	irq_wake_thread(ctx->virq, &ctx->ctx);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(&ctx->ctx.done,
							    W7_ITH_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->ctx.thread_calls));
	KUNIT_EXPECT_TRUE(test, w7_ith_wait_threads_inactive(desc));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&desc->threads_active));
	KUNIT_EXPECT_EQ(test, 0UL, desc->threads_oneshot);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->chip.unmask_calls));

	free_irq(ctx->virq, &ctx->ctx);
	w7_ith_case_free(ctx);
}

static void w7_ith_test_forced(struct kunit *test)
{
	struct w7_ith_case *ctx;
	struct irq_desc *desc;
	struct irqaction *primary;
	struct irqaction *secondary;
	int ret;

	irq_thread_state_test_set_force(true);
	ctx = w7_ith_case_alloc("w7-ithread-forced");
	if (!ctx) {
		irq_thread_state_test_set_force(false);
		KUNIT_ASSERT_NOT_NULL(test, ctx);
	}
	desc = irq_to_desc(ctx->virq);
	KUNIT_ASSERT_PTR_NE(test, desc, NULL);
	ctx->ctx.primary_result = IRQ_WAKE_THREAD;

	ret = request_threaded_irq(ctx->virq, w7_ith_primary, w7_ith_thread, 0,
				   "w7-ithread-forced", &ctx->ctx);
	KUNIT_ASSERT_EQ(test, 0, ret);
	primary = desc->action;
	KUNIT_ASSERT_PTR_NE(test, primary, NULL);
	secondary = primary->secondary;
	KUNIT_ASSERT_PTR_NE(test, secondary, NULL);
	KUNIT_EXPECT_TRUE(test, primary->flags & IRQF_ONESHOT);
	KUNIT_EXPECT_TRUE(test, test_bit(IRQTF_FORCED_THREAD,
					 &primary->thread_flags));
	KUNIT_EXPECT_PTR_EQ(test, primary, desc->action);
	KUNIT_EXPECT_TRUE(test, primary->handler != w7_ith_primary);
	KUNIT_EXPECT_TRUE(test, primary->thread_fn == w7_ith_primary);
	KUNIT_EXPECT_TRUE(test, secondary->thread_fn == w7_ith_thread);
	KUNIT_ASSERT_PTR_NE(test, primary->thread, NULL);
	KUNIT_ASSERT_PTR_NE(test, secondary->thread, NULL);

	irq_wake_thread(ctx->virq, &ctx->ctx);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(&ctx->ctx.done,
							    W7_ITH_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->ctx.primary_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->ctx.thread_calls));
	KUNIT_EXPECT_TRUE(test, ctx->ctx.primary_in_softirq);
	if (!IS_ENABLED(CONFIG_PREEMPT_RT))
		KUNIT_EXPECT_TRUE(test, ctx->ctx.primary_irqs_disabled);
	KUNIT_EXPECT_TRUE(test, w7_ith_wait_threads_inactive(desc));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&desc->threads_active));

	free_irq(ctx->virq, &ctx->ctx);
	irq_thread_state_test_set_force(false);
	w7_ith_case_free(ctx);
}

struct w7_ith_worker {
	struct w7_ith_ctx *ctx;
	unsigned int virq;
	struct completion done;
	unsigned int iterations;
	bool success;
};

static int w7_ith_workerfn(void *data)
{
	struct w7_ith_worker *worker = data;
	unsigned int i;

	worker->success = true;
	for (i = 0; i < worker->iterations; i++) {
		reinit_completion(&worker->ctx->done);
		irq_wake_thread(worker->virq, worker->ctx);
		if (!wait_for_completion_timeout(&worker->ctx->done,
						 W7_ITH_TIMEOUT)) {
			worker->success = false;
			break;
		}
	}
	complete(&worker->done);
	set_current_state(TASK_INTERRUPTIBLE);
	while (!kthread_should_stop()) {
		schedule();
		set_current_state(TASK_INTERRUPTIBLE);
	}
	__set_current_state(TASK_RUNNING);
	return 0;
}

static void w7_ith_test_concurrent(struct kunit *test)
{
	struct w7_ith_case *cases[W7_ITH_WORKERS] = {};
	struct w7_ith_worker workers[W7_ITH_WORKERS] = {};
	struct task_struct *tasks[W7_ITH_WORKERS] = {};
	unsigned int index;
	bool created = true;

	for (index = 0; index < W7_ITH_WORKERS; index++) {
		cases[index] = w7_ith_case_alloc("w7-ithread-concurrent");
		KUNIT_ASSERT_NOT_NULL(test, cases[index]);
		KUNIT_ASSERT_EQ(test, 0,
				request_threaded_irq(
					cases[index]->virq, NULL, w7_ith_thread,
					IRQF_ONESHOT, "w7-ithread-concurrent",
					&cases[index]->ctx));
		workers[index].ctx = &cases[index]->ctx;
		workers[index].virq = cases[index]->virq;
		workers[index].iterations = W7_ITH_ITERATIONS;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(w7_ith_workerfn, &workers[index],
					   "w7-ithread-worker-%u", index);
		if (IS_ERR(tasks[index])) {
			tasks[index] = NULL;
			created = false;
			break;
		}
	}

	for (index = 0; index < W7_ITH_WORKERS; index++) {
		if (!tasks[index])
			continue;
		KUNIT_EXPECT_TRUE(
			test, wait_for_completion_timeout(&workers[index].done,
							  W7_ITH_TIMEOUT));
		KUNIT_EXPECT_TRUE(test, workers[index].success);
	}
	for (index = 0; index < W7_ITH_WORKERS; index++) {
		if (tasks[index])
			kthread_stop(tasks[index]);
	}
	KUNIT_EXPECT_TRUE(test, created);

	for (index = 0; index < W7_ITH_WORKERS; index++) {
		if (!cases[index])
			continue;
		KUNIT_EXPECT_EQ(test, W7_ITH_ITERATIONS,
				atomic_read(&cases[index]->ctx.thread_calls));
		free_irq(cases[index]->virq, &cases[index]->ctx);
		w7_ith_case_free(cases[index]);
	}
}

#ifdef CONFIG_RUST_IRQ_THREAD_STATE

static void w7_ith_test_observe_all(struct kunit *test)
{
	struct w7_ith_case *normal;
	struct w7_ith_case *forced;
	struct irqaction dtor_action = {
		.name = "w7-ithread-observe-dtor",
	};
	struct irqaction *primary;
	int ret;

	normal = w7_ith_case_alloc("w7-ithread-observe-normal");
	KUNIT_ASSERT_NOT_NULL(test, normal);
	rust_irq_thread_state_test_reset();

	ret = request_threaded_irq(normal->virq, NULL, w7_ith_thread,
				   IRQF_ONESHOT, "w7-ithread-observe-normal",
				   &normal->ctx);
	KUNIT_ASSERT_EQ(test, 0, ret);
	irq_wake_thread(normal->virq, &normal->ctx);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(&normal->ctx.done,
							    W7_ITH_TIMEOUT));
	free_irq(normal->virq, &normal->ctx);

	forced = w7_ith_case_alloc("w7-ithread-observe-forced");
	KUNIT_ASSERT_NOT_NULL(test, forced);
	forced->ctx.primary_result = IRQ_WAKE_THREAD;
	irq_thread_state_test_set_force(true);
	ret = request_threaded_irq(forced->virq, w7_ith_primary, w7_ith_thread,
				   0, "w7-ithread-observe-forced",
				   &forced->ctx);
	KUNIT_ASSERT_EQ(test, 0, ret);
	irq_wake_thread(forced->virq, &forced->ctx);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(&forced->ctx.done,
							    W7_ITH_TIMEOUT));
	primary = irq_to_desc(forced->virq)->action;
	KUNIT_ASSERT_PTR_NE(test, primary, NULL);
	free_irq(forced->virq, &forced->ctx);
	irq_thread_state_test_set_force(false);

	dtor_action.irq = forced->virq;
	dtor_action.thread_mask = 1;
	set_bit(IRQTF_EXIT_WORK, &dtor_action.thread_flags);
	irq_thread_state_test_set_exiting(true);
	irq_thread_dtor(&dtor_action.thread_dtor);
	irq_thread_state_test_set_exiting(false);
	KUNIT_EXPECT_FALSE(test, test_bit(IRQTF_EXIT_WORK,
					  &dtor_action.thread_flags));

	KUNIT_EXPECT_TRUE(test, rust_irq_thread_state_test_observe_all());
	KUNIT_EXPECT_TRUE(test, rust_irq_thread_state_test_state_clear());
	w7_ith_case_free(forced);
	w7_ith_case_free(normal);
}

struct w7_ith_fail_ctx {
	struct w7_ith_case *scenario;
	struct irqaction action;
	struct irqaction secondary;
	struct irqaction *allocated_secondary;
	bool force_touched;
};

static void w7_ith_action_init(struct irqaction *action, unsigned int virq,
			       struct w7_ith_ctx *ctx, const char *name)
{
	memset(action, 0, sizeof(*action));
	action->handler = w7_ith_primary;
	action->thread_fn = w7_ith_thread;
	action->dev_id = ctx;
	action->irq = virq;
	action->thread_mask = 1;
	action->name = name;
}

static struct w7_ith_fail_ctx *w7_ith_fail_ctx_alloc(const char *name)
{
	struct w7_ith_fail_ctx *ctx;
	struct irq_desc *desc;
	struct irq_data *data;

	ctx = kzalloc_obj(*ctx);
	if (!ctx)
		return NULL;
	ctx->scenario = w7_ith_case_alloc(name);
	if (!ctx->scenario) {
		kfree(ctx);
		return NULL;
	}
	w7_ith_action_init(&ctx->action, ctx->scenario->virq,
			   &ctx->scenario->ctx, "w7-ithread-");
	w7_ith_action_init(&ctx->secondary, ctx->scenario->virq,
			   &ctx->scenario->ctx, "w7-ithread-");

	desc = irq_to_desc(ctx->scenario->virq);
	data = irq_desc_get_irq_data(desc);
	desc->action = &ctx->action;
	desc->istate &= ~IRQS_ONESHOT;
	desc->threads_oneshot = 0;
	atomic_set(&desc->threads_active, 0);
	atomic_set(&desc->threads_handled, 0);
	irqd_clear(data,
		   IRQD_IRQ_MASKED | IRQD_IRQ_DISABLED | IRQD_IRQ_INPROGRESS);
	return ctx;
}

static void w7_ith_raw_stop(struct task_struct **thread)
{
	struct task_struct *task = *thread;

	if (!task)
		return;
	*thread = NULL;
	kthread_stop_put(task);
}

static void w7_ith_fail_ctx_free(struct w7_ith_fail_ctx *ctx)
{
	struct irq_desc *desc;

	if (!ctx)
		return;
	if (ctx->scenario) {
		desc = irq_to_desc(ctx->scenario->virq);
		if (desc && desc->action == &ctx->action)
			desc->action = NULL;
	}
	w7_ith_raw_stop(&ctx->action.thread);
	if (ctx->action.secondary == &ctx->secondary)
		w7_ith_raw_stop(&ctx->secondary.thread);
	if (ctx->allocated_secondary) {
		w7_ith_raw_stop(&ctx->allocated_secondary->thread);
		kfree(ctx->allocated_secondary);
	}
	if (ctx->force_touched)
		irq_thread_state_test_set_force(false);
	w7_ith_case_free(ctx->scenario);
	kfree(ctx);
}

static int w7_ith_start_action_thread(struct w7_ith_fail_ctx *ctx,
				      struct irqaction *action, bool secondary)
{
	struct irq_desc *desc = irq_to_desc(ctx->scenario->virq);
	int ret;

	ret = setup_irq_thread(action, ctx->scenario->virq, secondary);
	if (ret)
		return ret;
	wake_up_and_wait_for_irq_thread_ready(desc, action);
	return 0;
}

static void w7_ith_check_outcome(struct kunit *test, u32 entry, u32 stage,
				 bool inject)
{
	if (inject) {
		KUNIT_EXPECT_EQ(test, 1, rust_irq_thread_state_test_failures());
		KUNIT_EXPECT_GT(test,
				rust_irq_thread_state_test_count(
					entry, RUST_IRQ_THREAD_STAGE_ROLLBACK),
				0);
		if (entry != RUST_IRQ_THREAD_ENTRY_CHECK_AFFINITY) {
			KUNIT_EXPECT_EQ(
				test, 0,
				rust_irq_thread_state_test_count(
					entry, RUST_IRQ_THREAD_STAGE_COMPLETE));
		}
	} else {
		KUNIT_EXPECT_EQ(test, 0, rust_irq_thread_state_test_failures());
		KUNIT_EXPECT_EQ(test, 0,
				rust_irq_thread_state_test_count(
					entry, RUST_IRQ_THREAD_STAGE_ROLLBACK));
		KUNIT_EXPECT_GT(test,
				rust_irq_thread_state_test_count(
					entry, RUST_IRQ_THREAD_STAGE_COMPLETE),
				0);
		if (stage == RUST_IRQ_THREAD_STAGE_PROGRESS)
			KUNIT_EXPECT_GT(test,
					rust_irq_thread_state_test_count(
						entry,
						RUST_IRQ_THREAD_STAGE_PROGRESS),
					0);
	}
	KUNIT_EXPECT_TRUE(test, rust_irq_thread_state_test_state_clear());
}

static noinline_for_stack bool w7_ith_wait_observed(u32 entry)
{
	unsigned long timeout = jiffies + W7_ITH_TIMEOUT;

	while (time_before(jiffies, timeout)) {
		if (rust_irq_thread_state_test_count(
			    entry, RUST_IRQ_THREAD_STAGE_ENTRY))
			return true;
		cond_resched();
	}
	return false;
}

static noinline_for_stack void
w7_ith_prepare_injection(struct kunit *test, u32 entry, u32 stage, bool inject)
{
	rust_irq_thread_state_test_reset();
	if (inject)
		rust_irq_thread_state_test_fail_stage(entry, stage);
}

static noinline_for_stack void
w7_ith_failure_thread_entries(struct kunit *test, struct w7_ith_fail_ctx *ctx,
			      u32 entry, u32 stage, bool inject)
{
	switch (entry) {
	case RUST_IRQ_THREAD_ENTRY_WAKE_PUBLIC:
		KUNIT_ASSERT_EQ(test, 0,
				w7_ith_start_action_thread(ctx, &ctx->action,
							   false));
		w7_ith_prepare_injection(test, entry, stage, inject);
		irq_wake_thread(ctx->scenario->virq, &ctx->scenario->ctx);
		if (!inject) {
			KUNIT_ASSERT_TRUE(test,
					  wait_for_completion_timeout(
						  &ctx->scenario->ctx.done,
						  W7_ITH_TIMEOUT));
			KUNIT_EXPECT_EQ(
				test, 1,
				atomic_read(&ctx->scenario->ctx.thread_calls));
		}
		break;
	case RUST_IRQ_THREAD_ENTRY_THREAD:
	case RUST_IRQ_THREAD_ENTRY_WAIT:
	case RUST_IRQ_THREAD_ENTRY_CHECK_AFFINITY:
	case RUST_IRQ_THREAD_ENTRY_READY:
		KUNIT_ASSERT_EQ(test, 0,
				setup_irq_thread(&ctx->action,
						 ctx->scenario->virq, false));
		w7_ith_prepare_injection(test, entry, stage, inject);
		wake_up_process(ctx->action.thread);
		KUNIT_ASSERT_TRUE(test, w7_ith_wait_observed(entry));
		w7_ith_raw_stop(&ctx->action.thread);
		break;
	}
}

static noinline_for_stack void
w7_ith_failure_handler_entries(struct kunit *test, struct w7_ith_fail_ctx *ctx,
			       struct irq_desc *desc, struct irq_data *data,
			       u32 entry, u32 stage, bool inject)
{
	int ret;

	switch (entry) {
	case RUST_IRQ_THREAD_ENTRY_THREAD_FN:
		w7_ith_prepare_injection(test, entry, stage, inject);
		ret = irq_thread_fn(desc, &ctx->action);
		if (inject) {
			KUNIT_EXPECT_EQ(test, IRQ_NONE, ret);
		} else {
			KUNIT_EXPECT_EQ(test, IRQ_HANDLED, ret);
			KUNIT_EXPECT_EQ(
				test, 1,
				atomic_read(&ctx->scenario->ctx.thread_calls));
		}
		break;
	case RUST_IRQ_THREAD_ENTRY_FORCED_FN:
		w7_ith_prepare_injection(test, entry, stage, inject);
		ret = irq_forced_thread_fn(desc, &ctx->action);
		if (inject) {
			KUNIT_EXPECT_EQ(test, IRQ_NONE, ret);
		} else {
			KUNIT_EXPECT_EQ(test, IRQ_HANDLED, ret);
			KUNIT_EXPECT_EQ(
				test, 1,
				atomic_read(&ctx->scenario->ctx.thread_calls));
			KUNIT_EXPECT_TRUE(test,
					  ctx->scenario->ctx.thread_in_softirq);
		}
		break;
	case RUST_IRQ_THREAD_ENTRY_FINALIZE_ONESHOT:
		desc->istate |= IRQS_ONESHOT;
		desc->threads_oneshot = 1;
		irqd_set(data, IRQD_IRQ_MASKED);
		w7_ith_prepare_injection(test, entry, stage, inject);
		irq_finalize_oneshot(desc, &ctx->action);
		if (inject) {
			KUNIT_EXPECT_EQ(test, 1UL, desc->threads_oneshot);
			KUNIT_EXPECT_EQ(
				test, 0,
				atomic_read(&ctx->scenario->chip.unmask_calls));
		} else {
			KUNIT_EXPECT_EQ(test, 0UL, desc->threads_oneshot);
			KUNIT_EXPECT_EQ(
				test, 1,
				atomic_read(&ctx->scenario->chip.unmask_calls));
		}
		break;
	}
}

static noinline_for_stack void
w7_ith_failure_wait_entries(struct kunit *test, struct w7_ith_fail_ctx *ctx,
			    struct irq_desc *desc, u32 entry, u32 stage,
			    bool inject)
{
	switch (entry) {
	case RUST_IRQ_THREAD_ENTRY_WAKE_SECONDARY:
		ctx->action.secondary = &ctx->secondary;
		KUNIT_ASSERT_EQ(test, 0,
				w7_ith_start_action_thread(ctx, &ctx->secondary,
							   true));
		w7_ith_prepare_injection(test, entry, stage, inject);
		irq_wake_secondary(desc, &ctx->action);
		if (!inject) {
			KUNIT_ASSERT_TRUE(test,
					  wait_for_completion_timeout(
						  &ctx->scenario->ctx.done,
						  W7_ITH_TIMEOUT));
			KUNIT_EXPECT_EQ(
				test, 1,
				atomic_read(&ctx->scenario->ctx.thread_calls));
		}
		break;
	case RUST_IRQ_THREAD_ENTRY_WAKE_WAITQ:
		atomic_set(&desc->threads_active, 1);
		w7_ith_prepare_injection(test, entry, stage, inject);
		wake_threads_waitq(desc);
		KUNIT_EXPECT_EQ(test, inject ? 1 : 0,
				atomic_read(&desc->threads_active));
		break;
	case RUST_IRQ_THREAD_ENTRY_WAIT_READY:
		KUNIT_ASSERT_EQ(test, 0,
				setup_irq_thread(&ctx->action,
						 ctx->scenario->virq, false));
		w7_ith_prepare_injection(test, entry, stage, inject);
		wake_up_and_wait_for_irq_thread_ready(desc, &ctx->action);
		if (!inject) {
			KUNIT_EXPECT_TRUE(test,
					  test_bit(IRQTF_READY,
						   &ctx->action.thread_flags));
		} else {
			KUNIT_EXPECT_FALSE(test,
					   test_bit(IRQTF_READY,
						    &ctx->action.thread_flags));
		}
		break;
	}
}

static noinline_for_stack void
w7_ith_failure_setup_entries(struct kunit *test, struct w7_ith_fail_ctx *ctx,
			     struct irq_desc *desc, u32 entry, u32 stage,
			     bool inject)
{
	int ret;

	switch (entry) {
	case RUST_IRQ_THREAD_ENTRY_SETUP_FORCED:
		irq_thread_state_test_set_force(true);
		ctx->force_touched = true;
		w7_ith_prepare_injection(test, entry, stage, inject);
		ret = irq_setup_forced_threading(&ctx->action);
		if (inject) {
			KUNIT_EXPECT_EQ(test, -EINVAL, ret);
			KUNIT_EXPECT_PTR_EQ(test, NULL, ctx->action.secondary);
			KUNIT_EXPECT_TRUE(test,
					  !test_bit(IRQTF_FORCED_THREAD,
						    &ctx->action.thread_flags));
		} else {
			KUNIT_EXPECT_EQ(test, 0, ret);
			KUNIT_ASSERT_PTR_NE(test, ctx->action.secondary, NULL);
			ctx->allocated_secondary = ctx->action.secondary;
			KUNIT_EXPECT_TRUE(test,
					  test_bit(IRQTF_FORCED_THREAD,
						   &ctx->action.thread_flags));
		}
		break;
	case RUST_IRQ_THREAD_ENTRY_SETUP_THREAD:
		w7_ith_prepare_injection(test, entry, stage, inject);
		ret = setup_irq_thread(&ctx->action, ctx->scenario->virq,
				       false);
		if (inject) {
			KUNIT_EXPECT_EQ(test, -EINVAL, ret);
			KUNIT_EXPECT_PTR_EQ(test, NULL, ctx->action.thread);
		} else {
			KUNIT_EXPECT_EQ(test, 0, ret);
			KUNIT_EXPECT_PTR_NE(test, ctx->action.thread, NULL);
		}
		break;
	case RUST_IRQ_THREAD_ENTRY_DTOR:
		set_bit(IRQTF_RUNTHREAD, &ctx->action.thread_flags);
		set_bit(IRQTF_EXIT_WORK, &ctx->action.thread_flags);
		atomic_set(&desc->threads_active, 1);
		w7_ith_prepare_injection(test, entry, stage, inject);
		irq_thread_state_test_set_exiting(true);
		irq_thread_dtor(&ctx->action.thread_dtor);
		irq_thread_state_test_set_exiting(false);
		if (inject) {
			KUNIT_EXPECT_TRUE(test,
					  test_bit(IRQTF_RUNTHREAD,
						   &ctx->action.thread_flags));
			KUNIT_EXPECT_TRUE(test,
					  test_bit(IRQTF_EXIT_WORK,
						   &ctx->action.thread_flags));
			KUNIT_EXPECT_EQ(test, 1,
					atomic_read(&desc->threads_active));
		} else {
			KUNIT_EXPECT_FALSE(test,
					   test_bit(IRQTF_RUNTHREAD,
						    &ctx->action.thread_flags));
			KUNIT_EXPECT_FALSE(test,
					   test_bit(IRQTF_EXIT_WORK,
						    &ctx->action.thread_flags));
			KUNIT_EXPECT_EQ(test, 0,
					atomic_read(&desc->threads_active));
		}
		break;
	case RUST_IRQ_THREAD_ENTRY_STOP:
		KUNIT_ASSERT_EQ(test, 0,
				w7_ith_start_action_thread(ctx, &ctx->action,
							   false));
		w7_ith_prepare_injection(test, entry, stage, inject);
		irq_stop_thread(&ctx->action);
		if (!inject) {
			KUNIT_EXPECT_FALSE(test,
					   test_bit(IRQTF_EXIT_WORK,
						    &ctx->action.thread_flags));
			ctx->action.thread = NULL;
		}
		break;
	}
}

static noinline_for_stack void
w7_ith_failure_call(struct kunit *test, u32 entry, u32 stage, bool inject)
{
	struct w7_ith_fail_ctx *ctx = w7_ith_fail_ctx_alloc("w7-ithread-fail");
	struct irq_desc *desc;
	struct irq_data *data;

	KUNIT_ASSERT_NOT_NULL(test, ctx);
	desc = irq_to_desc(ctx->scenario->virq);
	data = irq_desc_get_irq_data(desc);

	switch (entry) {
	case RUST_IRQ_THREAD_ENTRY_WAKE_PUBLIC:
	case RUST_IRQ_THREAD_ENTRY_THREAD:
	case RUST_IRQ_THREAD_ENTRY_WAIT:
	case RUST_IRQ_THREAD_ENTRY_CHECK_AFFINITY:
	case RUST_IRQ_THREAD_ENTRY_READY:
		w7_ith_failure_thread_entries(test, ctx, entry, stage, inject);
		break;
	case RUST_IRQ_THREAD_ENTRY_THREAD_FN:
	case RUST_IRQ_THREAD_ENTRY_FORCED_FN:
	case RUST_IRQ_THREAD_ENTRY_FINALIZE_ONESHOT:
		w7_ith_failure_handler_entries(test, ctx, desc, data, entry,
					       stage, inject);
		break;
	case RUST_IRQ_THREAD_ENTRY_WAKE_SECONDARY:
	case RUST_IRQ_THREAD_ENTRY_WAKE_WAITQ:
	case RUST_IRQ_THREAD_ENTRY_WAIT_READY:
		w7_ith_failure_wait_entries(test, ctx, desc, entry, stage,
					    inject);
		break;
	case RUST_IRQ_THREAD_ENTRY_SETUP_FORCED:
	case RUST_IRQ_THREAD_ENTRY_SETUP_THREAD:
	case RUST_IRQ_THREAD_ENTRY_DTOR:
	case RUST_IRQ_THREAD_ENTRY_STOP:
		w7_ith_failure_setup_entries(test, ctx, desc, entry, stage,
					     inject);
		break;
	}

	w7_ith_check_outcome(test, entry, stage, inject);
	w7_ith_fail_ctx_free(ctx);
}

static noinline_for_stack void w7_ith_failure_matrix(struct kunit *test,
						     u32 stage)
{
	u32 entry;

	for (entry = RUST_IRQ_THREAD_ENTRY_WAKE_PUBLIC;
	     entry <= RUST_IRQ_THREAD_ENTRY_STOP; entry++) {
		w7_ith_failure_call(test, entry, stage, true);
		w7_ith_failure_call(test, entry, stage, false);
	}
}

static void w7_ith_test_entry_failures(struct kunit *test)
{
	w7_ith_failure_matrix(test, RUST_IRQ_THREAD_STAGE_ENTRY);
}

static void w7_ith_test_progress_failures(struct kunit *test)
{
	w7_ith_failure_matrix(test, RUST_IRQ_THREAD_STAGE_PROGRESS);
}

#endif /* CONFIG_RUST_IRQ_THREAD_STATE */

/* clang-format off */
static struct kunit_case w7_ith_test_cases[] = {
	KUNIT_CASE(w7_ith_test_oneshot),
	KUNIT_CASE(w7_ith_test_forced),
	KUNIT_CASE(w7_ith_test_concurrent),
#ifdef CONFIG_RUST_IRQ_THREAD_STATE
	KUNIT_CASE(w7_ith_test_observe_all),
	KUNIT_CASE(w7_ith_test_entry_failures),
	KUNIT_CASE(w7_ith_test_progress_failures),
#endif
	{}
};

/* clang-format on */

static struct kunit_suite w7_ith_test_suite = {
	.name = "irq-thread-state",
	.test_cases = w7_ith_test_cases,
};

kunit_test_suite(w7_ith_test_suite);
