// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/err.h>
#include <linux/irq.h>
#include <linux/irqnr.h>
#include <linux/kthread.h>
#include <linux/rcupdate.h>
#include <linux/smp.h>

#include <linux/irq-descriptor-ref-rust.h>

#include "../../kernel/irq/internals.h"

#define IRQ_DESCRIPTOR_REF_TEST_WORKERS 4
#define IRQ_DESCRIPTOR_REF_TEST_ITERATIONS 256
#define IRQ_DESCRIPTOR_REF_TEST_TIMEOUT (10 * HZ)

#ifdef CONFIG_RUST_IRQ_DESCRIPTOR_REF_STATE
static void irq_descriptor_ref_test_expect_stage(
	struct kunit *test,
	struct irq_descriptor_ref_state_test_context *context,
	unsigned int stage, unsigned int expected)
{
	KUNIT_EXPECT_EQ_MSG(test, expected,
			    READ_ONCE(context->stage_counts[stage]),
			    "IRQ descriptor reference stage %u", stage);
}

static void irq_descriptor_ref_test_reset(
	struct irq_descriptor_ref_state_test_context *context,
	unsigned int initial_count)
{
	rust_irq_descriptor_ref_state_test_reset(context, initial_count);
}

static void irq_descriptor_ref_test_init_rollback(struct kunit *test)
{
	struct irq_descriptor_ref_state_test_context context;

	irq_descriptor_ref_test_reset(&context, 4);
	WRITE_ONCE(context.failure_point,
		   RUST_IRQ_DESCRIPTOR_REF_STATE_FAIL_INIT_AFTER_PUBLISH);
	rust_irq_descriptor_ref_state_test_init(&context);
	KUNIT_EXPECT_EQ(test, 4U, READ_ONCE(context.ref_count));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.failure_count));
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_INIT_ROLLBACK, 1);
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_INIT_COMPLETE, 1);

	WRITE_ONCE(context.failure_point,
		   RUST_IRQ_DESCRIPTOR_REF_STATE_NO_FAILURE);
	rust_irq_descriptor_ref_state_test_init(&context);
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.ref_count));
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_INIT_PUBLISH, 2);
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_INIT_COMPLETE, 2);
}

static void irq_descriptor_ref_test_get_state(struct kunit *test)
{
	struct irq_descriptor_ref_state_test_context context;

	irq_descriptor_ref_test_reset(&context, 1);
	KUNIT_EXPECT_TRUE(test,
			  rust_irq_descriptor_ref_state_test_get(&context));
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(context.ref_count));
	KUNIT_EXPECT_TRUE(test,
			  rust_irq_descriptor_ref_state_test_get(&context));
	KUNIT_EXPECT_EQ(test, 3U, READ_ONCE(context.ref_count));

	rust_irq_descriptor_ref_state_test_put(&context);
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(context.ref_count));
	KUNIT_EXPECT_EQ(
		test, 0U,
		READ_ONCE(
			context.stage_counts
				[RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RCU_SCHEDULED]));
	rust_irq_descriptor_ref_state_test_put(&context);
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.ref_count));

	rust_irq_descriptor_ref_state_test_put(&context);
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(context.ref_count));
	irq_descriptor_ref_test_expect_stage(
		test, &context, RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_PUT_FINAL,
		1);
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RCU_SCHEDULED, 1);

	KUNIT_EXPECT_FALSE(test,
			   rust_irq_descriptor_ref_state_test_get(&context));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(context.ref_count));
	irq_descriptor_ref_test_expect_stage(
		test, &context, RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_GET_FAILED,
		1);
}

static void irq_descriptor_ref_test_get_rollback(struct kunit *test)
{
	struct irq_descriptor_ref_state_test_context context;

	irq_descriptor_ref_test_reset(&context, 1);
	WRITE_ONCE(context.failure_point,
		   RUST_IRQ_DESCRIPTOR_REF_STATE_FAIL_GET_AFTER_ACQUIRE);
	KUNIT_EXPECT_FALSE(test,
			   rust_irq_descriptor_ref_state_test_get(&context));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.ref_count));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.failure_count));
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_GET_ACQUIRED, 1);
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_GET_ROLLBACK, 1);

	WRITE_ONCE(context.failure_point,
		   RUST_IRQ_DESCRIPTOR_REF_STATE_NO_FAILURE);
	KUNIT_EXPECT_TRUE(test,
			  rust_irq_descriptor_ref_state_test_get(&context));
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(context.ref_count));
	rust_irq_descriptor_ref_state_test_put(&context);
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.ref_count));
}

static void irq_descriptor_ref_test_put_state(struct kunit *test)
{
	struct irq_descriptor_ref_state_test_context context;

	irq_descriptor_ref_test_reset(&context, 2);
	rust_irq_descriptor_ref_state_test_put(&context);
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.ref_count));
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_PUT_NONFINAL, 1);
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RCU_SCHEDULED, 0);

	rust_irq_descriptor_ref_state_test_put(&context);
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(context.ref_count));
	irq_descriptor_ref_test_expect_stage(
		test, &context, RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_PUT_FINAL,
		1);
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RCU_SCHEDULED, 1);
}

static void irq_descriptor_ref_test_put_rollback(struct kunit *test)
{
	struct irq_descriptor_ref_state_test_context context;

	irq_descriptor_ref_test_reset(&context, 2);
	WRITE_ONCE(context.failure_point,
		   RUST_IRQ_DESCRIPTOR_REF_STATE_FAIL_PUT_AFTER_RELEASE);
	rust_irq_descriptor_ref_state_test_put(&context);
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(context.ref_count));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.failure_count));
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_PUT_ROLLBACK, 1);
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RCU_SCHEDULED, 0);

	WRITE_ONCE(context.failure_point,
		   RUST_IRQ_DESCRIPTOR_REF_STATE_NO_FAILURE);
	rust_irq_descriptor_ref_state_test_put(&context);
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.ref_count));
}

static void irq_descriptor_ref_test_rcu_handoff(struct kunit *test)
{
	struct irq_descriptor_ref_state_test_context context;

	irq_descriptor_ref_test_reset(&context, 0);
	rust_irq_descriptor_ref_state_test_schedule(&context);
	irq_descriptor_ref_test_expect_stage(
		test, &context, RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RCU_ENTRY,
		1);
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RCU_SCHEDULED, 1);
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RCU_COMPLETE, 1);
}

static void irq_descriptor_ref_test_delayed_release(struct kunit *test)
{
	struct irq_descriptor_ref_state_test_context context;

	irq_descriptor_ref_test_reset(&context, 0);
	rust_irq_descriptor_ref_state_test_delayed(&context);
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_DELAYED_ENTRY, 1);
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_DELAYED_KOBJECT, 1);
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_DELAYED_COMPLETE, 1);
}

static void irq_descriptor_ref_test_final_release(struct kunit *test)
{
	struct irq_descriptor_ref_state_test_context context;

	irq_descriptor_ref_test_reset(&context, 0);
	rust_irq_descriptor_ref_state_test_final(&context);
	KUNIT_EXPECT_EQ(test, 3U, READ_ONCE(context.free_order_count));
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(context.free_order[0]));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(context.free_order[1]));
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(context.free_order[2]));
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RELEASE_ENTRY, 1);
	irq_descriptor_ref_test_expect_stage(
		test, &context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RELEASE_COMPLETE, 1);
}

struct irq_descriptor_ref_test_worker {
	struct irq_descriptor_ref_test_workers *workers;
	struct completion started;
	struct completion done;
	unsigned int index;
	int result;
};

struct irq_descriptor_ref_test_workers {
	struct irq_descriptor_ref_state_test_context context;
	struct completion gate;
	struct irq_descriptor_ref_test_worker
		workers[IRQ_DESCRIPTOR_REF_TEST_WORKERS];
	struct task_struct *tasks[IRQ_DESCRIPTOR_REF_TEST_WORKERS];
	bool task_refs[IRQ_DESCRIPTOR_REF_TEST_WORKERS];
};

static const char *const
	irq_descriptor_ref_test_worker_names[IRQ_DESCRIPTOR_REF_TEST_WORKERS] = {
		"irq-ref-worker-0",
		"irq-ref-worker-1",
		"irq-ref-worker-2",
		"irq-ref-worker-3",
	};

static int irq_descriptor_ref_test_worker_fn(void *data)
{
	struct irq_descriptor_ref_test_worker *worker = data;
	struct irq_descriptor_ref_test_workers *workers = worker->workers;
	unsigned int iteration;

	complete(&worker->started);
	wait_for_completion(&workers->gate);

	for (iteration = 0; iteration < IRQ_DESCRIPTOR_REF_TEST_ITERATIONS;
	     iteration++) {
		if (!rust_irq_descriptor_ref_state_test_get(
			    &workers->context)) {
			WRITE_ONCE(worker->result, -EIO);
			break;
		}
		rust_irq_descriptor_ref_state_test_put(&workers->context);
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return READ_ONCE(worker->result);
}

static void irq_descriptor_ref_test_stop_workers(void *data)
{
	struct irq_descriptor_ref_test_workers *workers = data;
	unsigned int index;

	complete_all(&workers->gate);
	for (index = 0; index < IRQ_DESCRIPTOR_REF_TEST_WORKERS; index++) {
		struct task_struct *task = workers->tasks[index];

		if (!task)
			continue;
		kthread_stop(task);
		put_task_struct(task);
		workers->tasks[index] = NULL;
		workers->task_refs[index] = false;
	}
}

static void irq_descriptor_ref_test_concurrent_four_workers(struct kunit *test)
{
	struct irq_descriptor_ref_test_workers *workers;
	struct task_struct *task;
	unsigned int index;
	int ret;

	if (num_online_cpus() < IRQ_DESCRIPTOR_REF_TEST_WORKERS) {
		kunit_skip(
			test,
			"four-worker IRQ descriptor references require four CPUs");
	}

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	irq_descriptor_ref_test_reset(&workers->context, 1);
	init_completion(&workers->gate);

	ret = kunit_add_action_or_reset(
		test, irq_descriptor_ref_test_stop_workers, workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	for (index = 0; index < IRQ_DESCRIPTOR_REF_TEST_WORKERS; index++) {
		struct irq_descriptor_ref_test_worker *worker =
			&workers->workers[index];
		unsigned int cpu = index % num_online_cpus();

		init_completion(&worker->started);
		init_completion(&worker->done);
		worker->workers = workers;
		worker->index = index;
		WRITE_ONCE(worker->result, 0);
		task = kthread_create_on_cpu(
			irq_descriptor_ref_test_worker_fn, worker, cpu,
			irq_descriptor_ref_test_worker_names[index]);
		KUNIT_ASSERT_FALSE(test, IS_ERR(task));
		get_task_struct(task);
		workers->tasks[index] = task;
		workers->task_refs[index] = true;
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(task));
	}

	for (index = 0; index < IRQ_DESCRIPTOR_REF_TEST_WORKERS; index++) {
		KUNIT_ASSERT_GT(test,
				wait_for_completion_timeout(
					&workers->workers[index].started,
					IRQ_DESCRIPTOR_REF_TEST_TIMEOUT),
				0);
	}
	complete_all(&workers->gate);

	for (index = 0; index < IRQ_DESCRIPTOR_REF_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(
			    &workers->workers[index].done,
			    IRQ_DESCRIPTOR_REF_TEST_TIMEOUT)) {
			KUNIT_FAIL(test, "IRQ reference worker %u timed out\n",
				   index);
			return;
		}
		KUNIT_EXPECT_EQ(test, 0,
				READ_ONCE(workers->workers[index].result));
	}

	KUNIT_EXPECT_EQ(
		test,
		IRQ_DESCRIPTOR_REF_TEST_WORKERS *
			IRQ_DESCRIPTOR_REF_TEST_ITERATIONS,
		READ_ONCE(
			workers->context.stage_counts
				[RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_GET_ACQUIRED]));
	KUNIT_EXPECT_EQ(
		test,
		IRQ_DESCRIPTOR_REF_TEST_WORKERS *
			IRQ_DESCRIPTOR_REF_TEST_ITERATIONS,
		READ_ONCE(
			workers->context.stage_counts
				[RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_PUT_NONFINAL]));
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(workers->context.ref_count));
	irq_descriptor_ref_test_expect_stage(
		test, &workers->context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RCU_SCHEDULED, 0);

	rust_irq_descriptor_ref_state_test_put(&workers->context);
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(workers->context.ref_count));
	irq_descriptor_ref_test_expect_stage(
		test, &workers->context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_PUT_FINAL, 1);
	irq_descriptor_ref_test_expect_stage(
		test, &workers->context,
		RUST_IRQ_DESCRIPTOR_REF_STATE_STAGE_RCU_SCHEDULED, 1);

	for (index = 0; index < IRQ_DESCRIPTOR_REF_TEST_WORKERS; index++) {
		task = workers->tasks[index];
		ret = kthread_stop(task);
		KUNIT_EXPECT_EQ(test, 0, ret);
		put_task_struct(task);
		workers->tasks[index] = NULL;
		workers->task_refs[index] = false;
	}
	kunit_remove_action(test, irq_descriptor_ref_test_stop_workers,
			    workers);
}
#endif

static void irq_descriptor_ref_test_public_lifecycle(struct kunit *test)
{
	struct irq_desc *desc;
	int irq;

	irq = __irq_alloc_descs(-1, 1, 1, NUMA_NO_NODE, NULL, NULL);
	KUNIT_ASSERT_GE_MSG(test, irq, 0,
			    "unable to allocate sparse IRQ descriptor");
	desc = irq_to_desc(irq);
	if (!desc) {
		irq_free_descs(irq, 1);
		KUNIT_FAIL(test,
			   "allocated sparse IRQ descriptor is invisible");
		return;
	}

	KUNIT_EXPECT_TRUE(test, irq_desc_get_ref(desc));
	irq_desc_put_ref(desc);
	irq_free_descs(irq, 1);
	KUNIT_EXPECT_NULL(test, irq_to_desc(irq));
	rcu_barrier();
}

static struct kunit_case irq_descriptor_ref_test_cases[] = {
#ifdef CONFIG_RUST_IRQ_DESCRIPTOR_REF_STATE
	KUNIT_CASE(irq_descriptor_ref_test_init_rollback),
	KUNIT_CASE(irq_descriptor_ref_test_get_state),
	KUNIT_CASE(irq_descriptor_ref_test_get_rollback),
	KUNIT_CASE(irq_descriptor_ref_test_put_state),
	KUNIT_CASE(irq_descriptor_ref_test_put_rollback),
	KUNIT_CASE(irq_descriptor_ref_test_rcu_handoff),
	KUNIT_CASE(irq_descriptor_ref_test_delayed_release),
	KUNIT_CASE(irq_descriptor_ref_test_final_release),
#endif
	KUNIT_CASE(irq_descriptor_ref_test_public_lifecycle),
#ifdef CONFIG_RUST_IRQ_DESCRIPTOR_REF_STATE
	KUNIT_CASE(irq_descriptor_ref_test_concurrent_four_workers),
#endif
	{}
};

static struct kunit_suite irq_descriptor_ref_test_suite = {
	.name = "irq_descriptor_ref_state",
	.test_cases = irq_descriptor_ref_test_cases,
};

kunit_test_suite(irq_descriptor_ref_test_suite);

MODULE_DESCRIPTION("KUnit tests for sparse IRQ descriptor reference state");
MODULE_LICENSE("GPL");
