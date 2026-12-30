// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/cpu.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/irqflags.h>
#include <linux/kernel.h>
#include <linux/kthread.h>
#include <linux/percpu.h>
#include <linux/preempt.h>
#include <linux/sched.h>
#include <linux/smp.h>
#include <linux/softirq-action-state-rust.h>

#define SOFTIRQ_STATE_TEST_WORKERS 4
#define SOFTIRQ_STATE_TEST_TIMEOUT (10 * HZ)
#define SOFTIRQ_STATE_TEST_UNLIMITED UINT_MAX

#ifdef CONFIG_RUST_SOFTIRQ_ACTION_STATE
static DEFINE_PER_CPU(struct softirq_action_state_test_context *,
		      softirq_action_state_test_context);

static void softirq_state_test_callback(unsigned int nr)
{
	struct softirq_action_state_test_context *context;

	context = this_cpu_read(softirq_action_state_test_context);
	if (WARN_ON_ONCE(!context))
		return;

	context->action_calls[nr]++;
	if (context->action_order_count < ARRAY_SIZE(context->action_order))
		context->action_order[context->action_order_count++] = nr;

	if (context->callback_next_mask && context->callback_next_calls) {
		context->pending |= context->callback_next_mask;
		if (context->callback_next_calls !=
		    SOFTIRQ_STATE_TEST_UNLIMITED)
			context->callback_next_calls--;
	}

	context->preempt_count += context->callback_preempt_delta;
}

#define SOFTIRQ_STATE_TEST_ACTION(nr)                    \
	static void softirq_state_test_action_##nr(void) \
	{                                                \
		softirq_state_test_callback(nr);         \
	}

SOFTIRQ_STATE_TEST_ACTION(0)
SOFTIRQ_STATE_TEST_ACTION(1)
SOFTIRQ_STATE_TEST_ACTION(2)
SOFTIRQ_STATE_TEST_ACTION(3)
SOFTIRQ_STATE_TEST_ACTION(4)
SOFTIRQ_STATE_TEST_ACTION(5)
SOFTIRQ_STATE_TEST_ACTION(6)
SOFTIRQ_STATE_TEST_ACTION(7)
SOFTIRQ_STATE_TEST_ACTION(8)
SOFTIRQ_STATE_TEST_ACTION(9)

static void (*const softirq_state_test_actions[NR_SOFTIRQS])(void) = {
	softirq_state_test_action_0, softirq_state_test_action_1,
	softirq_state_test_action_2, softirq_state_test_action_3,
	softirq_state_test_action_4, softirq_state_test_action_5,
	softirq_state_test_action_6, softirq_state_test_action_7,
	softirq_state_test_action_8, softirq_state_test_action_9,
};

static void
softirq_state_test_init(struct softirq_action_state_test_context *context)
{
	memset(context, 0, sizeof(*context));
	context->current_flags = PF_MEMALLOC | 0x80UL;
	context->jiffies = 100;
	context->max_time = 200;
	context->max_restart = 10;
	context->failure_point = UINT_MAX;
}

static void softirq_state_test_register_all(
	struct softirq_action_state_test_context *context)
{
	unsigned int nr;

	for (nr = 0; nr < NR_SOFTIRQS; nr++)
		rust_softirq_action_state_test_open(
			context, nr, softirq_state_test_actions[nr]);
}

static void
softirq_state_test_enter(struct softirq_action_state_test_context *context)
{
	preempt_disable();
	this_cpu_write(softirq_action_state_test_context, context);
}

static void softirq_state_test_leave(void)
{
	this_cpu_write(softirq_action_state_test_context, NULL);
	preempt_enable();
}

static void
softirq_state_test_handle(struct kunit *test,
			  struct softirq_action_state_test_context *context,
			  bool ksirqd)
{
	unsigned long flags;

	local_irq_save(flags);
	softirq_state_test_enter(context);
	rust_softirq_action_state_test_handle(context, ksirqd);
	softirq_state_test_leave();
	local_irq_restore(flags);
}

static void softirq_state_test_expect_stage(
	struct kunit *test, struct softirq_action_state_test_context *context,
	unsigned int stage, unsigned int expected)
{
	KUNIT_EXPECT_EQ_MSG(test, expected, context->stage_counts[stage],
			    "softirq state stage %u", stage);
}
#endif

#ifdef CONFIG_RUST_SOFTIRQ_ACTION_STATE
static void softirq_state_test_registration_raise(struct kunit *test)
{
	struct softirq_action_state_test_context context;

	softirq_state_test_init(&context);
	rust_softirq_action_state_test_open(&context, 3,
					    softirq_state_test_action_3);
	KUNIT_EXPECT_TRUE(test, context.actions[3].action ==
					softirq_state_test_action_3);
	softirq_state_test_expect_stage(
		test, &context, RUST_SOFTIRQ_ACTION_STATE_STAGE_OPEN_PUBLISH,
		1);
	softirq_state_test_expect_stage(
		test, &context, RUST_SOFTIRQ_ACTION_STATE_STAGE_OPEN_COMPLETE,
		1);

	context.failure_point =
		RUST_SOFTIRQ_ACTION_STATE_FAILURE_OPEN_AFTER_PUBLISH;
	rust_softirq_action_state_test_open(&context, 3,
					    softirq_state_test_action_5);
	KUNIT_EXPECT_TRUE(test, context.actions[3].action ==
					softirq_state_test_action_3);
	KUNIT_EXPECT_EQ(test, 1U, context.failure_count);
	softirq_state_test_expect_stage(
		test, &context, RUST_SOFTIRQ_ACTION_STATE_STAGE_OPEN_ROLLBACK,
		1);

	context.failure_point = UINT_MAX;
	context.irqs_enabled = false;
	context.in_interrupt = true;
	rust_softirq_action_state_test_raise_irqoff(&context, 3);
	rust_softirq_action_state_test_raise_irqoff(&context, 3);
	KUNIT_EXPECT_EQ(test, BIT(3), context.pending);
	KUNIT_EXPECT_EQ(test, 0U, context.wake_ksoftirqd);
	KUNIT_EXPECT_EQ(test, 0U, context.action_calls[3]);

	context.pending = BIT(5);
	context.failure_point =
		RUST_SOFTIRQ_ACTION_STATE_FAILURE_RAISE_AFTER_PENDING;
	rust_softirq_action_state_test_raise_irqoff(&context, 3);
	KUNIT_EXPECT_EQ(test, BIT(5), context.pending);
	softirq_state_test_expect_stage(
		test, &context, RUST_SOFTIRQ_ACTION_STATE_STAGE_RAISE_ROLLBACK,
		1);

	context.failure_point = UINT_MAX;
	context.irqs_enabled = true;
	context.in_interrupt = false;
	rust_softirq_action_state_test_raise(&context, 2);
	KUNIT_EXPECT_EQ(test, BIT(5) | BIT(2), context.pending);
	KUNIT_EXPECT_EQ(test, 1U, context.wake_ksoftirqd);
	KUNIT_EXPECT_TRUE(test, context.irqs_enabled);
}

static void softirq_state_test_dispatch_restart(struct kunit *test)
{
	struct softirq_action_state_test_context context;

	softirq_state_test_init(&context);
	softirq_state_test_register_all(&context);
	context.pending = BIT(0) | BIT(4) | BIT(7);
	context.callback_next_mask = BIT(2);
	context.callback_next_calls = 1;

	softirq_state_test_handle(test, &context, false);

	KUNIT_EXPECT_EQ(test, 4U, context.action_order_count);
	KUNIT_EXPECT_EQ(test, 0U, context.action_order[0]);
	KUNIT_EXPECT_EQ(test, 4U, context.action_order[1]);
	KUNIT_EXPECT_EQ(test, 7U, context.action_order[2]);
	KUNIT_EXPECT_EQ(test, 2U, context.action_order[3]);
	KUNIT_EXPECT_EQ(test, 0U, context.pending);
	KUNIT_EXPECT_EQ(test, 0U, context.preempt_count);
	KUNIT_EXPECT_FALSE(test, context.irqs_enabled);
	KUNIT_EXPECT_EQ(test, 0U, context.wake_ksoftirqd);
	KUNIT_EXPECT_EQ(test, 0x80UL | PF_MEMALLOC, context.current_flags);
	KUNIT_EXPECT_EQ(test, 0U, context.diagnostics);
	softirq_state_test_expect_stage(
		test, &context,
		RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_RESTART, 1);
	softirq_state_test_expect_stage(
		test, &context, RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_ACTION,
		4);
	softirq_state_test_expect_stage(
		test, &context, RUST_SOFTIRQ_ACTION_STATE_STAGE_CONTEXT_BEGIN,
		1);
	softirq_state_test_expect_stage(
		test, &context, RUST_SOFTIRQ_ACTION_STATE_STAGE_CONTEXT_END, 1);
}

static void softirq_state_test_bounded_policy(struct kunit *test)
{
	struct softirq_action_state_test_context context;

	softirq_state_test_init(&context);
	softirq_state_test_register_all(&context);
	context.pending = BIT(1);
	context.callback_next_mask = BIT(1);
	context.callback_next_calls = SOFTIRQ_STATE_TEST_UNLIMITED;
	context.max_restart = 3;

	softirq_state_test_handle(test, &context, true);

	KUNIT_EXPECT_EQ(test, 3U, context.action_calls[1]);
	KUNIT_EXPECT_EQ(test, 1U, context.wake_ksoftirqd);
	KUNIT_EXPECT_EQ(test, 3U, context.rcu_qs);
	KUNIT_EXPECT_EQ(test, BIT(1), context.pending);
	KUNIT_EXPECT_EQ(
		test, 2U,
		context.stage_counts
			[RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_RESTART]);

	softirq_state_test_init(&context);
	softirq_state_test_register_all(&context);
	context.pending = BIT(2);
	context.callback_next_mask = BIT(2);
	context.callback_next_calls = SOFTIRQ_STATE_TEST_UNLIMITED;
	context.need_resched = true;
	softirq_state_test_handle(test, &context, false);
	KUNIT_EXPECT_EQ(test, 1U, context.action_calls[2]);
	KUNIT_EXPECT_EQ(test, 1U, context.wake_ksoftirqd);
	KUNIT_EXPECT_EQ(test, BIT(2), context.pending);

	softirq_state_test_init(&context);
	softirq_state_test_register_all(&context);
	context.pending = BIT(3);
	context.callback_next_mask = BIT(3);
	context.callback_next_calls = SOFTIRQ_STATE_TEST_UNLIMITED;
	context.jiffies = 500;
	context.max_time = 0;
	softirq_state_test_handle(test, &context, false);
	KUNIT_EXPECT_EQ(test, 1U, context.action_calls[3]);
	KUNIT_EXPECT_EQ(test, 1U, context.wake_ksoftirqd);
	KUNIT_EXPECT_EQ(test, BIT(3), context.pending);
}

static void softirq_state_test_preempt_repair(struct kunit *test)
{
	struct softirq_action_state_test_context context;

	softirq_state_test_init(&context);
	softirq_state_test_register_all(&context);
	context.pending = BIT(1);
	context.callback_preempt_delta = 4;

	softirq_state_test_handle(test, &context, false);

	KUNIT_EXPECT_EQ(test, 1U, context.action_calls[1]);
	KUNIT_EXPECT_EQ(test, 1U, context.diagnostics);
	KUNIT_EXPECT_EQ(test, 1U, context.preempt_repairs);
	KUNIT_EXPECT_EQ(test, 0U, context.preempt_count);
	KUNIT_EXPECT_EQ(test, 0U, context.pending);
	softirq_state_test_expect_stage(
		test, &context, RUST_SOFTIRQ_ACTION_STATE_STAGE_PREEMPT_REPAIR,
		1);
}

static void softirq_state_test_failure_recovery(struct kunit *test)
{
	struct softirq_action_state_test_context context;

	softirq_state_test_init(&context);
	softirq_state_test_register_all(&context);
	context.pending = BIT(6);
	context.failure_point =
		RUST_SOFTIRQ_ACTION_STATE_FAILURE_DISPATCH_AFTER_CLEAR;

	softirq_state_test_handle(test, &context, false);

	KUNIT_EXPECT_EQ(test, BIT(6), context.pending);
	KUNIT_EXPECT_EQ(test, 0U, context.action_calls[6]);
	KUNIT_EXPECT_EQ(test, 1U, context.failure_count);
	KUNIT_EXPECT_EQ(test, 0U, context.preempt_count);
	KUNIT_EXPECT_FALSE(test, context.irqs_enabled);
	softirq_state_test_expect_stage(
		test, &context,
		RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_FAILURE, 1);
	softirq_state_test_expect_stage(
		test, &context,
		RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_ROLLBACK, 1);
	softirq_state_test_expect_stage(
		test, &context, RUST_SOFTIRQ_ACTION_STATE_STAGE_CONTEXT_BEGIN,
		1);
	softirq_state_test_expect_stage(
		test, &context, RUST_SOFTIRQ_ACTION_STATE_STAGE_CONTEXT_END, 1);

	context.failure_point = UINT_MAX;
	softirq_state_test_handle(test, &context, false);
	KUNIT_EXPECT_EQ(test, 1U, context.action_calls[6]);
	KUNIT_EXPECT_EQ(test, 0U, context.pending);
	KUNIT_EXPECT_EQ(test, 0U, context.preempt_count);
}

static void softirq_state_test_daemon_handoff(struct kunit *test)
{
	struct softirq_action_state_test_context context;
	unsigned long flags;

	softirq_state_test_init(&context);
	softirq_state_test_register_all(&context);
	context.pending = BIT(0);
	local_irq_save(flags);
	softirq_state_test_enter(&context);
	rust_softirq_action_state_test_run_ksoftirqd(&context);
	softirq_state_test_leave();
	local_irq_restore(flags);
	KUNIT_EXPECT_EQ(test, 1U, context.action_calls[0]);
	KUNIT_EXPECT_EQ(test, 1U, context.rcu_qs);
	KUNIT_EXPECT_EQ(test, 1U, context.cond_resched);
	KUNIT_EXPECT_TRUE(test, context.irqs_enabled);

	softirq_state_test_init(&context);
	local_irq_save(flags);
	softirq_state_test_enter(&context);
	rust_softirq_action_state_test_run_ksoftirqd(&context);
	softirq_state_test_leave();
	local_irq_restore(flags);
	KUNIT_EXPECT_EQ(test, 0U, context.cond_resched);
	softirq_state_test_expect_stage(
		test, &context, RUST_SOFTIRQ_ACTION_STATE_STAGE_RUN_BEGIN, 1);
	softirq_state_test_expect_stage(
		test, &context, RUST_SOFTIRQ_ACTION_STATE_STAGE_RUN_END, 1);

	softirq_state_test_init(&context);
	softirq_state_test_register_all(&context);
	context.timer_pending = BIT(2) | BIT(5);
	local_irq_save(flags);
	softirq_state_test_enter(&context);
	rust_softirq_action_state_test_run_ktimerd(&context);
	softirq_state_test_leave();
	local_irq_restore(flags);
	KUNIT_EXPECT_EQ(test, 0U, context.timer_pending);
	KUNIT_EXPECT_EQ(test, 2U, context.action_order_count);
	KUNIT_EXPECT_EQ(test, 2U, context.action_order[0]);
	KUNIT_EXPECT_EQ(test, 5U, context.action_order[1]);
	KUNIT_EXPECT_EQ(test, 0U, context.pending);
	KUNIT_EXPECT_TRUE(test, context.irqs_enabled);
	softirq_state_test_expect_stage(
		test, &context, RUST_SOFTIRQ_ACTION_STATE_STAGE_TIMER_TRANSFER,
		1);
}
#endif

#ifdef CONFIG_RUST_SOFTIRQ_ACTION_STATE
static void softirq_state_test_production_daemon_state(struct kunit *test)
{
	unsigned long pending;
	unsigned long timer_pending;
	unsigned long flags;

	local_irq_save(flags);
	pending = local_softirq_pending();
	timer_pending = local_timers_pending_force_th();

	set_softirq_pending(BIT(TIMER_SOFTIRQ));
	KUNIT_EXPECT_EQ(test, 1, ksoftirqd_should_run(raw_smp_processor_id()));
	set_softirq_pending(0);
	KUNIT_EXPECT_EQ(test, 0, ksoftirqd_should_run(raw_smp_processor_id()));

	__this_cpu_write(pending_timer_softirq, 0);
	raise_ktimers_thread(TIMER_SOFTIRQ);
	KUNIT_EXPECT_EQ(test, BIT(TIMER_SOFTIRQ),
			local_timers_pending_force_th());
	KUNIT_EXPECT_EQ(test, 1, ktimerd_should_run(raw_smp_processor_id()));
	__this_cpu_write(pending_timer_softirq, 0);
	KUNIT_EXPECT_EQ(test, 0, ktimerd_should_run(raw_smp_processor_id()));

	set_softirq_pending(pending);
	__this_cpu_write(pending_timer_softirq, timer_pending);
	local_irq_restore(flags);
}
#endif

#ifdef CONFIG_RUST_SOFTIRQ_ACTION_STATE
static void softirq_state_test_do_and_invoke(struct kunit *test)
{
	struct softirq_action_state_test_context context;
	unsigned int expected_plan;
	unsigned long flags;

	softirq_state_test_init(&context);
	context.in_interrupt = true;
	context.irqs_enabled = true;
	rust_softirq_action_state_test_do(&context);
	KUNIT_EXPECT_EQ(test, 0U, context.irq_saves);
	softirq_state_test_expect_stage(
		test, &context, RUST_SOFTIRQ_ACTION_STATE_STAGE_DO_BLOCKED, 1);

	softirq_state_test_init(&context);
	softirq_state_test_register_all(&context);
	context.irqs_enabled = true;
	context.pending = BIT(0);
	local_irq_save(flags);
	softirq_state_test_enter(&context);
	rust_softirq_action_state_test_do(&context);
	softirq_state_test_leave();
	local_irq_restore(flags);
	KUNIT_EXPECT_EQ(test, 1U, context.action_calls[0]);
	KUNIT_EXPECT_EQ(test, 0U, context.pending);
	KUNIT_EXPECT_TRUE(test, context.irqs_enabled);
	KUNIT_EXPECT_EQ(test, 1U, context.irq_saves);
	KUNIT_EXPECT_EQ(test, 1U, context.irq_restores);

	softirq_state_test_init(&context);
	softirq_state_test_register_all(&context);
	context.pending = BIT(1);
#ifdef CONFIG_HAVE_IRQ_EXIT_ON_IRQ_STACK
	expected_plan = 0;
#else
	expected_plan = 1;
#endif
	local_irq_save(flags);
	softirq_state_test_enter(&context);
	KUNIT_EXPECT_EQ(test, expected_plan,
			rust_softirq_action_state_test_invoke(&context));
	softirq_state_test_leave();
	local_irq_restore(flags);
	KUNIT_EXPECT_EQ(test, 1U, context.action_calls[1]);
	KUNIT_EXPECT_EQ(test, 0U, context.pending);

	softirq_state_test_init(&context);
	context.pending = BIT(2);
	context.force_irqthreads = true;
	context.has_ksoftirqd = true;
	KUNIT_EXPECT_EQ(test, 2U,
			rust_softirq_action_state_test_invoke(&context));
	KUNIT_EXPECT_EQ(test, 1U, context.wake_ksoftirqd);
	KUNIT_EXPECT_EQ(test, BIT(2), context.pending);
	softirq_state_test_expect_stage(
		test, &context, RUST_SOFTIRQ_ACTION_STATE_STAGE_INVOKE_WAKE, 1);
}

struct softirq_state_test_worker {
	struct softirq_state_test_workers *workers;
	struct completion started;
	struct completion done;
	unsigned int index;
	unsigned int expected_cpu;
	atomic_t result;
};

struct softirq_state_test_workers {
	struct softirq_action_state_test_context
		contexts[SOFTIRQ_STATE_TEST_WORKERS];
	struct softirq_state_test_worker workers[SOFTIRQ_STATE_TEST_WORKERS];
	struct task_struct *tasks[SOFTIRQ_STATE_TEST_WORKERS];
	bool task_refs[SOFTIRQ_STATE_TEST_WORKERS];
	struct completion gate;
};

static const char *const softirq_state_test_worker_names[] = {
	"softirq-state-worker-0",
	"softirq-state-worker-1",
	"softirq-state-worker-2",
	"softirq-state-worker-3",
};

static int softirq_state_test_worker(void *data)
{
	struct softirq_state_test_worker *worker = data;
	struct softirq_state_test_workers *workers = worker->workers;
	struct softirq_action_state_test_context *context =
		&workers->contexts[worker->index];
	unsigned long flags;

	complete(&worker->started);
	wait_for_completion(&workers->gate);

	local_irq_save(flags);
	softirq_state_test_enter(context);
	if (smp_processor_id() != worker->expected_cpu)
		atomic_set(&worker->result, -EINVAL);
	else
		rust_softirq_action_state_test_handle(context, false);
	softirq_state_test_leave();
	local_irq_restore(flags);

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();

	return atomic_read(&worker->result);
}

static void softirq_state_test_stop_workers(void *data)
{
	struct softirq_state_test_workers *workers = data;
	unsigned int index;

	complete_all(&workers->gate);
	for (index = 0; index < SOFTIRQ_STATE_TEST_WORKERS; index++) {
		if (!workers->task_refs[index])
			continue;
		kthread_stop(workers->tasks[index]);
		put_task_struct(workers->tasks[index]);
		workers->tasks[index] = NULL;
		workers->task_refs[index] = false;
	}
}

static void softirq_state_test_concurrent_four_workers(struct kunit *test)
{
	struct softirq_state_test_workers *workers;
	struct task_struct *task;
	unsigned int index;
	int ret;

	if (num_online_cpus() < SOFTIRQ_STATE_TEST_WORKERS)
		kunit_skip(test,
			   "four-worker softirq isolation requires four CPUs");

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	init_completion(&workers->gate);

	ret = kunit_add_action_or_reset(test, softirq_state_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	for (index = 0; index < SOFTIRQ_STATE_TEST_WORKERS; index++) {
		struct softirq_state_test_worker *worker =
			&workers->workers[index];
		struct softirq_action_state_test_context *context =
			&workers->contexts[index];

		softirq_state_test_init(context);
		softirq_state_test_register_all(context);
		context->pending = BIT(index % NR_SOFTIRQS);

		init_completion(&worker->started);
		init_completion(&worker->done);
		worker->workers = workers;
		worker->index = index;
		worker->expected_cpu = index % num_online_cpus();
		atomic_set(&worker->result, 0);
		task = kthread_create_on_cpu(
			softirq_state_test_worker, worker, worker->expected_cpu,
			softirq_state_test_worker_names[index]);
		KUNIT_ASSERT_FALSE(test, IS_ERR(task));
		get_task_struct(task);
		workers->tasks[index] = task;
		workers->task_refs[index] = true;
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(task));
	}

	for (index = 0; index < SOFTIRQ_STATE_TEST_WORKERS; index++)
		KUNIT_ASSERT_GT(test,
				wait_for_completion_timeout(
					&workers->workers[index].started,
					SOFTIRQ_STATE_TEST_TIMEOUT),
				0);
	complete_all(&workers->gate);

	for (index = 0; index < SOFTIRQ_STATE_TEST_WORKERS; index++) {
		struct softirq_state_test_worker *worker =
			&workers->workers[index];
		struct softirq_action_state_test_context *context =
			&workers->contexts[index];

		if (!wait_for_completion_timeout(&worker->done,
						 SOFTIRQ_STATE_TEST_TIMEOUT)) {
			KUNIT_FAIL(
				test,
				"softirq worker %u timed out with result %d\n",
				index, atomic_read(&worker->result));
			return;
		}
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&worker->result));
		KUNIT_EXPECT_EQ(test, 1U,
				context->action_calls[index % NR_SOFTIRQS]);
		KUNIT_EXPECT_EQ(test, 0U, context->pending);
		KUNIT_EXPECT_EQ(test, 0U, context->preempt_count);
		KUNIT_EXPECT_EQ(test, index % NR_SOFTIRQS,
				(unsigned int)context->action_order[0]);
	}

	for (index = 0; index < SOFTIRQ_STATE_TEST_WORKERS; index++) {
		task = workers->tasks[index];
		ret = kthread_stop(task);
		KUNIT_EXPECT_EQ(test, 0, ret);
		put_task_struct(task);
		workers->tasks[index] = NULL;
		workers->task_refs[index] = false;
	}
	kunit_remove_action(test, softirq_state_test_stop_workers, workers);
}
#endif

static void softirq_state_test_public_raise(struct kunit *test)
{
	unsigned int pending;
	unsigned long flags;

	preempt_disable();
	local_irq_save(flags);
	pending = local_softirq_pending();
	set_softirq_pending(0);
	__raise_softirq_irqoff(TIMER_SOFTIRQ);
	KUNIT_EXPECT_EQ(test, BIT(TIMER_SOFTIRQ), local_softirq_pending());
	__raise_softirq_irqoff(TIMER_SOFTIRQ);
	KUNIT_EXPECT_EQ(test, BIT(TIMER_SOFTIRQ), local_softirq_pending());
	set_softirq_pending(0);
	raise_softirq_irqoff(TIMER_SOFTIRQ);
	KUNIT_EXPECT_EQ(test, BIT(TIMER_SOFTIRQ), local_softirq_pending());
	set_softirq_pending(0);
	raise_softirq(TIMER_SOFTIRQ);
	KUNIT_EXPECT_EQ(test, BIT(TIMER_SOFTIRQ), local_softirq_pending());
	set_softirq_pending(0);
	do_softirq();
	KUNIT_EXPECT_EQ(test, 0U, local_softirq_pending());
	set_softirq_pending(pending);
	local_irq_restore(flags);
	preempt_enable();
}

static struct kunit_case softirq_state_test_cases[] = {
#ifdef CONFIG_RUST_SOFTIRQ_ACTION_STATE
	KUNIT_CASE(softirq_state_test_registration_raise),
	KUNIT_CASE(softirq_state_test_dispatch_restart),
	KUNIT_CASE(softirq_state_test_bounded_policy),
	KUNIT_CASE(softirq_state_test_preempt_repair),
	KUNIT_CASE(softirq_state_test_failure_recovery),
	KUNIT_CASE(softirq_state_test_daemon_handoff),
	KUNIT_CASE(softirq_state_test_production_daemon_state),
#endif
	KUNIT_CASE(softirq_state_test_public_raise),
#ifdef CONFIG_RUST_SOFTIRQ_ACTION_STATE
	KUNIT_CASE(softirq_state_test_do_and_invoke),
	KUNIT_CASE(softirq_state_test_concurrent_four_workers),
#endif
	{}
};

static struct kunit_suite softirq_state_test_suite = {
	.name = "softirq_action_state",
	.test_cases = softirq_state_test_cases,
};

kunit_test_suite(softirq_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for generic softirq action state");
MODULE_LICENSE("GPL");
