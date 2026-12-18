// SPDX-License-Identifier: GPL-2.0-only
/*
 * Tests for the native stop-machine state.
 */

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/cpumask.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/stop_machine.h>
#include <linux/stop-machine-state-rust.h>
#include <linux/topology.h>

#define STOP_MACHINE_TEST_TIMEOUT (20 * HZ)
#define STOP_MACHINE_TEST_WORKERS 4
#define STOP_MACHINE_TEST_ITERATIONS 4

struct stop_machine_test_context {
	atomic_t calls;
	atomic_t irq_errors;
	int return_code;
	int return_cpu;
	int return_cpu_code;
};

static void stop_machine_test_context_init(struct stop_machine_test_context *context,
					   int return_code)
{
	atomic_set(&context->calls, 0);
	atomic_set(&context->irq_errors, 0);
	context->return_code = return_code;
	context->return_cpu = -1;
	context->return_cpu_code = 0;
}

static int stop_machine_test_callback(void *data)
{
	struct stop_machine_test_context *context = data;

	if (!irqs_disabled())
		atomic_inc(&context->irq_errors);
	atomic_inc(&context->calls);

	if (context->return_cpu >= 0 &&
	    smp_processor_id() == context->return_cpu)
		return context->return_cpu_code;

	return context->return_code;
}

static void stop_machine_test_policy(struct kunit *test)
{
	struct stop_machine_test_context context;
	cpumask_var_t target;
	unsigned int cpu;
	int ret;

	KUNIT_ASSERT_TRUE(test, zalloc_cpumask_var(&target, GFP_KERNEL));

	cpu = get_cpu();
	put_cpu();
	cpumask_clear(target);
	cpumask_set_cpu(cpu, target);

	stop_machine_test_context_init(&context, 0);
	ret = stop_machine(stop_machine_test_callback, &context, target);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.irq_errors));

	stop_machine_test_context_init(&context, -EAGAIN);
	ret = stop_machine(stop_machine_test_callback, &context, target);
	KUNIT_EXPECT_EQ(test, -EAGAIN, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.irq_errors));

	stop_machine_test_context_init(&context, 0);
	ret = stop_machine(stop_machine_test_callback, &context,
			   cpu_online_mask);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, num_online_cpus(),
			atomic_read(&context.calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.irq_errors));

	cpumask_clear(target);
	stop_machine_test_context_init(&context, 0);
	ret = stop_machine(stop_machine_test_callback, &context, target);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.irq_errors));

	free_cpumask_var(target);
}

static void stop_machine_test_cpuslocked_policy(struct kunit *test)
{
	struct stop_machine_test_context context;
	cpumask_var_t target;
	const struct cpumask *smt_mask;
	unsigned int cpu;
	int expected;
	int ret;

	KUNIT_ASSERT_TRUE(test, zalloc_cpumask_var(&target, GFP_KERNEL));

	cpu = get_cpu();
	put_cpu();
	cpumask_clear(target);
	cpumask_set_cpu(cpu, target);

	cpus_read_lock();

	stop_machine_test_context_init(&context, 0);
	ret = stop_machine_cpuslocked(stop_machine_test_callback,
				      &context, target);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.irq_errors));

	stop_machine_test_context_init(&context, -EAGAIN);
	ret = stop_machine_cpuslocked(stop_machine_test_callback,
				      &context, cpu_online_mask);
	KUNIT_EXPECT_EQ(test, -EAGAIN, ret);
	KUNIT_EXPECT_EQ(test, num_online_cpus(),
			atomic_read(&context.calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.irq_errors));

	cpumask_clear(target);
	stop_machine_test_context_init(&context, 0);
	ret = stop_machine_cpuslocked(stop_machine_test_callback,
				      &context, target);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.calls));

	cpu = cpumask_first(cpu_online_mask);
	smt_mask = cpu_smt_mask(cpu);
	expected = cpumask_weight(smt_mask);
	KUNIT_EXPECT_GT(test, expected, 0);

	stop_machine_test_context_init(&context, 0);
	ret = stop_core_cpuslocked(cpu, stop_machine_test_callback,
				   &context);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, expected, atomic_read(&context.calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.irq_errors));

	cpus_read_unlock();
	free_cpumask_var(target);
}

struct stop_machine_test_worker {
	struct stop_machine_test_context *context;
	unsigned int error;
	struct completion done;
};

static int stop_machine_test_worker(void *data)
{
	struct stop_machine_test_worker *worker = data;
	unsigned int iteration;
	int ret;

	for (iteration = 0; iteration < STOP_MACHINE_TEST_ITERATIONS;
	     iteration++) {
		ret = stop_machine(stop_machine_test_callback,
				   worker->context, cpu_online_mask);
		if (ret)
			worker->error++;
	}

	complete(&worker->done);
	return 0;
}

static void stop_machine_test_concurrent(struct kunit *test)
{
	struct stop_machine_test_context context;
	struct stop_machine_test_worker workers[STOP_MACHINE_TEST_WORKERS];
	struct task_struct *tasks[STOP_MACHINE_TEST_WORKERS] = { };
	unsigned long timeout;
	unsigned int created = 0;
	unsigned int index;
	bool all_done = true;
	int expected;

	stop_machine_test_context_init(&context, 0);
#ifdef CONFIG_RUST_STOP_MACHINE_STATE
	rust_stop_machine_state_test_reset();
#endif

	for (index = 0; index < STOP_MACHINE_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		workers[index].context = &context;
		workers[index].error = 0;
		tasks[index] = kthread_create(stop_machine_test_worker,
					      &workers[index],
					      "stop-machine-%u", index);
		if (IS_ERR(tasks[index]))
			break;
		created++;
	}

	for (index = 0; index < created; index++)
		wake_up_process(tasks[index]);

	for (index = 0; index < created; index++) {
		timeout = wait_for_completion_timeout(&workers[index].done,
						      STOP_MACHINE_TEST_TIMEOUT);
		if (!timeout) {
			all_done = false;
			KUNIT_FAIL(test, "stop-machine worker timed out");
			break;
		}
	}

	if (created != STOP_MACHINE_TEST_WORKERS) {
		KUNIT_FAIL(test, "could not create all stop-machine workers");
		return;
	}
	if (!all_done)
		return;

	for (index = 0; index < STOP_MACHINE_TEST_WORKERS; index++)
		KUNIT_EXPECT_EQ(test, 0U, workers[index].error);

	expected = STOP_MACHINE_TEST_WORKERS *
		   STOP_MACHINE_TEST_ITERATIONS * num_online_cpus();
	KUNIT_EXPECT_EQ(test, expected, atomic_read(&context.calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.irq_errors));

#ifdef CONFIG_RUST_STOP_MACHINE_STATE
	KUNIT_EXPECT_EQ(test, 0U,
			rust_stop_machine_state_test_failures());
	KUNIT_EXPECT_EQ(test,
			STOP_MACHINE_TEST_WORKERS *
			STOP_MACHINE_TEST_ITERATIONS,
			rust_stop_machine_state_test_count(
				RUST_STOP_MACHINE_ENTRY_STOP_MACHINE,
				RUST_STOP_MACHINE_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test,
			STOP_MACHINE_TEST_WORKERS *
			STOP_MACHINE_TEST_ITERATIONS,
			rust_stop_machine_state_test_count(
				RUST_STOP_MACHINE_ENTRY_CPUSLOCKED,
				RUST_STOP_MACHINE_STAGE_COMPLETE));
	KUNIT_EXPECT_TRUE(test, rust_stop_machine_state_test_state_clear());
#endif
}

#ifdef CONFIG_RUST_STOP_MACHINE_STATE

static void stop_machine_test_reset(void)
{
	rust_stop_machine_state_test_reset();
}

static u32 stop_machine_test_count(u32 entry, u32 stage)
{
	return rust_stop_machine_state_test_count(entry, stage);
}

static bool stop_machine_test_state_clear(void)
{
	return rust_stop_machine_state_test_state_clear();
}

static unsigned int stop_machine_test_expected_calls(u32 entry)
{
	unsigned int cpu;

	if (entry != RUST_STOP_MACHINE_ENTRY_CORE_CPUSLOCKED)
		return num_online_cpus();

	cpu = cpumask_first(cpu_online_mask);
	return cpumask_weight(cpu_smt_mask(cpu));
}

static int stop_machine_test_run_entry(u32 entry,
				       struct stop_machine_test_context *context)
{
	unsigned int cpu;
	int ret;

	switch (entry) {
	case RUST_STOP_MACHINE_ENTRY_CPUSLOCKED:
		cpus_read_lock();
		ret = stop_machine_cpuslocked(stop_machine_test_callback,
					      context, cpu_online_mask);
		cpus_read_unlock();
		return ret;
	case RUST_STOP_MACHINE_ENTRY_STOP_MACHINE:
		return stop_machine(stop_machine_test_callback, context,
				    cpu_online_mask);
	case RUST_STOP_MACHINE_ENTRY_CORE_CPUSLOCKED:
		cpus_read_lock();
		cpu = cpumask_first(cpu_online_mask);
		ret = stop_core_cpuslocked(cpu, stop_machine_test_callback,
					   context);
		cpus_read_unlock();
		return ret;
	case RUST_STOP_MACHINE_ENTRY_INACTIVE:
		rust_stop_machine_state_test_force_inactive();
		cpus_read_lock();
		preempt_disable();
		ret = stop_machine_from_inactive_cpu(
			stop_machine_test_callback, context, cpu_online_mask);
		preempt_enable();
		cpus_read_unlock();
		return ret;
	default:
		return -EINVAL;
	}
}

static void stop_machine_test_native_entries(struct kunit *test)
{
	struct stop_machine_test_context context;
	u32 entry;
	int ret;

	stop_machine_test_reset();

	for (entry = RUST_STOP_MACHINE_ENTRY_CPUSLOCKED;
	     entry <= RUST_STOP_MACHINE_ENTRY_INACTIVE; entry++) {
		stop_machine_test_context_init(&context, 0);
		ret = stop_machine_test_run_entry(entry, &context);
		KUNIT_EXPECT_EQ(test, 0, ret);
		KUNIT_EXPECT_EQ(test,
				stop_machine_test_expected_calls(entry),
				atomic_read(&context.calls));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.irq_errors));
		KUNIT_EXPECT_GT(test,
				stop_machine_test_count(
					entry, RUST_STOP_MACHINE_STAGE_COMPLETE),
				0U);
	}

	KUNIT_EXPECT_EQ(test, 0U,
			rust_stop_machine_state_test_failures());
	KUNIT_EXPECT_TRUE(test, stop_machine_test_state_clear());
	KUNIT_EXPECT_TRUE(test,
			  rust_stop_machine_state_test_observe_all());
}

static void stop_machine_test_early_boot(struct kunit *test)
{
	struct stop_machine_test_context context;
	int ret;

	stop_machine_test_reset();
	rust_stop_machine_state_test_force_early_boot();
	stop_machine_test_context_init(&context, -EAGAIN);

	cpus_read_lock();
	ret = stop_machine_cpuslocked(stop_machine_test_callback,
				      &context, cpu_online_mask);
	cpus_read_unlock();

	KUNIT_EXPECT_EQ(test, -EAGAIN, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.irq_errors));
	KUNIT_EXPECT_EQ(test, 1U,
			stop_machine_test_count(
				RUST_STOP_MACHINE_ENTRY_CPUSLOCKED,
				RUST_STOP_MACHINE_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test, 0U,
			stop_machine_test_count(
				RUST_STOP_MACHINE_ENTRY_CPUSLOCKED,
				RUST_STOP_MACHINE_STAGE_PROGRESS));
	KUNIT_EXPECT_EQ(test, 0U,
			rust_stop_machine_state_test_failures());
	KUNIT_EXPECT_TRUE(test, stop_machine_test_state_clear());
}

struct stop_machine_test_lock_holder {
	struct completion started;
	struct completion done;
};

static int stop_machine_test_lock_holder(void *data)
{
	struct stop_machine_test_lock_holder *holder = data;

	if (kthread_should_stop())
		return 0;

	rust_stop_machine_state_test_lock();
	complete(&holder->started);

	while (!kthread_should_stop() &&
	       !rust_stop_machine_state_test_trylock_failures())
		schedule_timeout_uninterruptible(1);

	rust_stop_machine_state_test_unlock();
	complete(&holder->done);
	return 0;
}

static void stop_machine_test_inactive(struct kunit *test)
{
	struct stop_machine_test_lock_holder holder;
	struct stop_machine_test_context context;
	struct task_struct *task = NULL;
	unsigned long timeout = 0;
	unsigned int cpu;
	u32 entry = RUST_STOP_MACHINE_ENTRY_INACTIVE;
	bool held = false;
	int ret;

	stop_machine_test_reset();
	stop_machine_test_context_init(&context, -ENOENT);

	if (num_online_cpus() > 1) {
		init_completion(&holder.started);
		init_completion(&holder.done);
		task = kthread_create(stop_machine_test_lock_holder, &holder,
				      "stop-machine-holder");
		if (IS_ERR(task)) {
			KUNIT_FAIL(test, "could not create lock holder");
		} else {
			wake_up_process(task);
			timeout = wait_for_completion_timeout(&holder.started,
							      STOP_MACHINE_TEST_TIMEOUT);
			held = timeout != 0;
			KUNIT_EXPECT_GT(test, timeout, 0UL);
		}
	}

	rust_stop_machine_state_test_force_inactive();
	cpus_read_lock();
	preempt_disable();
	cpu = smp_processor_id();
	context.return_cpu = cpu;
	context.return_cpu_code = -EAGAIN;
	ret = stop_machine_from_inactive_cpu(stop_machine_test_callback,
					     &context, cpu_online_mask);
	preempt_enable();
	cpus_read_unlock();

	if (!IS_ERR_OR_NULL(task))
		wait_for_completion_timeout(&holder.done,
					    STOP_MACHINE_TEST_TIMEOUT);

	KUNIT_EXPECT_EQ(test, -EAGAIN, ret);
	KUNIT_EXPECT_EQ(test, num_online_cpus(),
			atomic_read(&context.calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.irq_errors));
	if (held) {
		KUNIT_EXPECT_GT(test,
				rust_stop_machine_state_test_trylock_failures(),
				0U);
	}
	KUNIT_EXPECT_EQ(test, 1U,
			stop_machine_test_count(
				entry, RUST_STOP_MACHINE_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test, 0U,
			rust_stop_machine_state_test_failures());
	KUNIT_EXPECT_TRUE(test, stop_machine_test_state_clear());
}

static void stop_machine_test_entry_failure(struct kunit *test)
{
	struct stop_machine_test_context context;
	u32 entry;
	int ret;

	for (entry = RUST_STOP_MACHINE_ENTRY_CPUSLOCKED;
	     entry <= RUST_STOP_MACHINE_ENTRY_INACTIVE; entry++) {
		stop_machine_test_reset();
		stop_machine_test_context_init(&context, 0);
		rust_stop_machine_state_test_fail_next(entry);

		ret = stop_machine_test_run_entry(entry, &context);
		KUNIT_EXPECT_EQ(test, -EIO, ret);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.calls));
		KUNIT_EXPECT_EQ(test, 1U,
				stop_machine_test_count(
					entry, RUST_STOP_MACHINE_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, 0U,
				stop_machine_test_count(
					entry, RUST_STOP_MACHINE_STAGE_PROGRESS));
		KUNIT_EXPECT_EQ(test, 0U,
				stop_machine_test_count(
					entry, RUST_STOP_MACHINE_STAGE_ROLLBACK));
		KUNIT_EXPECT_EQ(test, 0U,
				stop_machine_test_count(
					entry, RUST_STOP_MACHINE_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(test, 1U,
				rust_stop_machine_state_test_failures());
		KUNIT_EXPECT_TRUE(test, stop_machine_test_state_clear());

		stop_machine_test_reset();
		stop_machine_test_context_init(&context, 0);
		ret = stop_machine_test_run_entry(entry, &context);
		KUNIT_EXPECT_EQ(test, 0, ret);
		KUNIT_EXPECT_EQ(test,
				stop_machine_test_expected_calls(entry),
				atomic_read(&context.calls));
		KUNIT_EXPECT_EQ(test, 1U,
				stop_machine_test_count(
					entry, RUST_STOP_MACHINE_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(test, 0U,
				rust_stop_machine_state_test_failures());
		KUNIT_EXPECT_TRUE(test, stop_machine_test_state_clear());
	}
}

static void stop_machine_test_progress_rollback(struct kunit *test)
{
	struct stop_machine_test_context context;
	u32 entry;
	int ret;

	for (entry = RUST_STOP_MACHINE_ENTRY_CPUSLOCKED;
	     entry <= RUST_STOP_MACHINE_ENTRY_INACTIVE; entry++) {
		stop_machine_test_reset();
		stop_machine_test_context_init(&context, 0);
		rust_stop_machine_state_test_fail_stage(
			entry, RUST_STOP_MACHINE_STAGE_PROGRESS);

		ret = stop_machine_test_run_entry(entry, &context);
		KUNIT_EXPECT_EQ(test, -EIO, ret);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.calls));
		KUNIT_EXPECT_EQ(test, 1U,
				stop_machine_test_count(
					entry, RUST_STOP_MACHINE_STAGE_PROGRESS));
		KUNIT_EXPECT_EQ(test, 1U,
				stop_machine_test_count(
					entry, RUST_STOP_MACHINE_STAGE_ROLLBACK));
		KUNIT_EXPECT_EQ(test, 0U,
				stop_machine_test_count(
					entry, RUST_STOP_MACHINE_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(test, 1U,
				rust_stop_machine_state_test_failures());
		KUNIT_EXPECT_TRUE(test, stop_machine_test_state_clear());

		stop_machine_test_reset();
		stop_machine_test_context_init(&context, 0);
		ret = stop_machine_test_run_entry(entry, &context);
		KUNIT_EXPECT_EQ(test, 0, ret);
		KUNIT_EXPECT_EQ(test,
				stop_machine_test_expected_calls(entry),
				atomic_read(&context.calls));
		KUNIT_EXPECT_EQ(test, 1U,
				stop_machine_test_count(
					entry, RUST_STOP_MACHINE_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(test, 0U,
				rust_stop_machine_state_test_failures());
		KUNIT_EXPECT_TRUE(test, stop_machine_test_state_clear());
	}
}

#endif /* CONFIG_RUST_STOP_MACHINE_STATE */

/* clang-format off */
static struct kunit_case stop_machine_test_cases[] = {
	KUNIT_CASE(stop_machine_test_policy),
	KUNIT_CASE(stop_machine_test_cpuslocked_policy),
	KUNIT_CASE(stop_machine_test_concurrent),
#ifdef CONFIG_RUST_STOP_MACHINE_STATE
	KUNIT_CASE(stop_machine_test_native_entries),
	KUNIT_CASE(stop_machine_test_early_boot),
	KUNIT_CASE(stop_machine_test_inactive),
	KUNIT_CASE(stop_machine_test_entry_failure),
	KUNIT_CASE(stop_machine_test_progress_rollback),
#endif
	{}
};

static struct kunit_suite stop_machine_test_suite = {
	.name = "stop-machine-state",
	.test_cases = stop_machine_test_cases,
};

kunit_test_suite(stop_machine_test_suite);
MODULE_DESCRIPTION("KUnit tests for native stop-machine state");
MODULE_LICENSE("GPL");
