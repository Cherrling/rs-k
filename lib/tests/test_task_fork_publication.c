// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/cpumask.h>
#include <linux/err.h>
#include <linux/kthread.h>
#include <linux/numa.h>
#include <linux/rcupdate.h>
#include <linux/sched.h>
#include <linux/sched/task.h>
#include <linux/task-fork-publication-rust.h>

#define TASK_FORK_PUBLICATION_TIMEOUT (5 * HZ)
#define TASK_FORK_PUBLICATION_WORKERS 4

struct task_fork_publication_context {
	struct completion started;
	struct completion release;
	struct completion done;
	unsigned int cpu;
	unsigned int state;
};

static int task_fork_publication_worker(void *data)
{
	struct task_fork_publication_context *context = data;

	WRITE_ONCE(context->cpu, raw_smp_processor_id());
	WRITE_ONCE(context->state, READ_ONCE(current->__state));
	complete(&context->started);
	wait_for_completion(&context->release);
	kthread_complete_and_exit(&context->done, 0);
}

static int task_fork_publication_park_worker(void *data)
{
	struct task_fork_publication_context *context = data;

	WRITE_ONCE(context->cpu, raw_smp_processor_id());
	WRITE_ONCE(context->state, READ_ONCE(current->__state));
	complete(&context->started);

	while (!kthread_should_stop())
		schedule();

	return 0;
}

static unsigned long task_fork_publication_wait(struct completion *completion)
{
	return wait_for_completion_timeout(completion,
					   TASK_FORK_PUBLICATION_TIMEOUT);
}

static void fork_pub_init_context(struct task_fork_publication_context *context)
{
	memset(context, 0, sizeof(*context));
	init_completion(&context->started);
	init_completion(&context->release);
	init_completion(&context->done);
}

static struct task_struct *
fork_pub_create_inactive(int (*fn)(void *), void *data, const char *name)
{
	struct kernel_clone_args args = {
		.flags = CLONE_VM | CLONE_UNTRACED | CLONE_FS | CLONE_FILES,
		.exit_signal = SIGCHLD,
		.fn = fn,
		.fn_arg = data,
		.name = name,
		.kthread = 1,
	};

	return copy_process(NULL, 0, NUMA_NO_NODE, &args);
}

static void
fork_pub_finish_inactive(struct kunit *test,
			 struct task_fork_publication_context *context)
{
	unsigned long timeout;

	timeout = task_fork_publication_wait(&context->started);
	KUNIT_ASSERT_NE(test, 0, timeout);
	complete(&context->release);
	timeout = task_fork_publication_wait(&context->done);
	KUNIT_ASSERT_NE(test, 0, timeout);
	rcu_barrier();
}

static void task_fork_publication_test_entry(struct kunit *test)
{
#ifdef CONFIG_RUST_TASK_FORK_PUBLICATION
	static const u32 mandatory_stages[] = {
		RUST_TASK_FORK_PUBLICATION_TEST_ENTRY,
		RUST_TASK_FORK_PUBLICATION_TEST_STATE_RUNNING,
		RUST_TASK_FORK_PUBLICATION_TEST_RECENT_CPU,
		RUST_TASK_FORK_PUBLICATION_TEST_CPU_SELECTED,
		RUST_TASK_FORK_PUBLICATION_TEST_RQ_LOCKED,
		RUST_TASK_FORK_PUBLICATION_TEST_CLOCK_UPDATED,
		RUST_TASK_FORK_PUBLICATION_TEST_UTIL_AVG_READY,
		RUST_TASK_FORK_PUBLICATION_TEST_ACTIVATED,
		RUST_TASK_FORK_PUBLICATION_TEST_TRACED,
		RUST_TASK_FORK_PUBLICATION_TEST_PREEMPTION,
		RUST_TASK_FORK_PUBLICATION_TEST_COMPLETE,
	};
#endif
	struct task_fork_publication_context context;
	struct task_struct *task;
	unsigned long timeout;
#ifdef CONFIG_RUST_TASK_FORK_PUBLICATION
	u32 entry_count = rust_fork_pub_test_entry_count();
	u32 complete_count = rust_fork_pub_test_complete_count();
	u32 before[ARRAY_SIZE(mandatory_stages)];
	u32 stage_count;
	int i;
#endif

#ifdef CONFIG_RUST_TASK_FORK_PUBLICATION
	for (i = 0; i < ARRAY_SIZE(mandatory_stages); i++)
		before[i] = rust_fork_pub_test_stage_count(mandatory_stages[i]);
#endif

	fork_pub_init_context(&context);
	task = kthread_run(task_fork_publication_park_worker, &context,
			   "fork-publication-entry");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	timeout = task_fork_publication_wait(&context.started);
	KUNIT_ASSERT_NE(test, 0, timeout);
	KUNIT_EXPECT_EQ(test, TASK_RUNNING, context.state);

	get_task_struct(task);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(task));
	rcu_barrier();

#ifdef CONFIG_RUST_TASK_FORK_PUBLICATION
	KUNIT_EXPECT_GT(test, rust_fork_pub_test_entry_count(), entry_count);
	KUNIT_EXPECT_GT(test, rust_fork_pub_test_complete_count(),
			complete_count);
	for (i = 0; i < ARRAY_SIZE(mandatory_stages); i++) {
		stage_count =
			rust_fork_pub_test_stage_count(mandatory_stages[i]);
		KUNIT_EXPECT_GT_MSG(test, stage_count, before[i], "stage %u",
				    mandatory_stages[i]);
	}
#endif
}

static void task_fork_publication_test_concurrent(struct kunit *test)
{
	struct task_fork_publication_context
		context[TASK_FORK_PUBLICATION_WORKERS];
	struct task_struct *tasks[TASK_FORK_PUBLICATION_WORKERS];
	unsigned long timeout;
	int i;
#ifdef CONFIG_RUST_TASK_FORK_PUBLICATION
	u32 entry_count = rust_fork_pub_test_entry_count();
	u32 complete_count = rust_fork_pub_test_complete_count();
#endif

	memset(tasks, 0, sizeof(tasks));
	for (i = 0; i < TASK_FORK_PUBLICATION_WORKERS; i++) {
		fork_pub_init_context(&context[i]);
		tasks[i] = kthread_run(task_fork_publication_park_worker,
				       &context[i], "fork-publication-%d", i);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}
	for (i = 0; i < TASK_FORK_PUBLICATION_WORKERS; i++) {
		timeout = task_fork_publication_wait(&context[i].started);
		KUNIT_ASSERT_NE(test, 0, timeout);
		KUNIT_EXPECT_EQ(test, TASK_RUNNING, context[i].state);
	}
	for (i = 0; i < TASK_FORK_PUBLICATION_WORKERS; i++) {
		get_task_struct(tasks[i]);
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[i]));
	}
	rcu_barrier();

#ifdef CONFIG_RUST_TASK_FORK_PUBLICATION
	KUNIT_EXPECT_GE(test, rust_fork_pub_test_entry_count(),
			entry_count + TASK_FORK_PUBLICATION_WORKERS);
	KUNIT_EXPECT_GE(test, rust_fork_pub_test_complete_count(),
			complete_count + TASK_FORK_PUBLICATION_WORKERS);
#endif
}

static void task_fork_publication_test_affinity(struct kunit *test)
{
	struct task_fork_publication_context context;
	struct task_struct *task;
	unsigned int cpu;
	int ret;

	if (num_online_cpus() < 2)
		kunit_skip(test, "affinity publication needs two online CPUs");

	cpu = cpumask_any_but(cpu_online_mask, raw_smp_processor_id());
	if (cpu >= nr_cpu_ids)
		kunit_skip(test, "no different online CPU is available");

	fork_pub_init_context(&context);
	task = fork_pub_create_inactive(task_fork_publication_worker, &context,
					"fork-publication-aff");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	KUNIT_EXPECT_EQ(test, TASK_NEW, READ_ONCE(task->__state));

	ret = set_cpus_allowed_ptr(task, cpumask_of(cpu));
	KUNIT_EXPECT_EQ(test, 0, ret);
	wake_up_new_task(task);
	fork_pub_finish_inactive(test, &context);

	KUNIT_EXPECT_EQ(test, cpu, context.cpu);
	KUNIT_EXPECT_EQ(test, TASK_RUNNING, context.state);
}

static void task_fork_publication_test_realtime(struct kunit *test)
{
	struct task_fork_publication_context context;
	struct task_struct *task;
#ifdef CONFIG_RUST_TASK_FORK_PUBLICATION
	const u32 task_woken_stage = RUST_TASK_FORK_PUBLICATION_TEST_TASK_WOKEN;
	u32 task_woken_count = rust_fork_pub_test_stage_count(task_woken_stage);
	u32 current_task_woken_count;
#endif

	fork_pub_init_context(&context);
	task = fork_pub_create_inactive(task_fork_publication_worker, &context,
					"fork-publication-rt");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	KUNIT_EXPECT_EQ(test, TASK_NEW, READ_ONCE(task->__state));

	sched_set_fifo(task);
	wake_up_new_task(task);
	fork_pub_finish_inactive(test, &context);

	KUNIT_EXPECT_EQ(test, TASK_RUNNING, context.state);
#ifdef CONFIG_RUST_TASK_FORK_PUBLICATION
	current_task_woken_count =
		rust_fork_pub_test_stage_count(task_woken_stage);
	KUNIT_EXPECT_GT(test, current_task_woken_count, task_woken_count);
#endif
}

static struct kunit_case task_fork_publication_test_cases[] = {
	KUNIT_CASE(task_fork_publication_test_entry),
	KUNIT_CASE(task_fork_publication_test_concurrent),
	KUNIT_CASE(task_fork_publication_test_affinity),
	KUNIT_CASE(task_fork_publication_test_realtime),
	{}
};

static struct kunit_suite task_fork_publication_test_suite = {
	.name = "task_fork_publication",
	.test_cases = task_fork_publication_test_cases,
};

kunit_test_suite(task_fork_publication_test_suite);

MODULE_DESCRIPTION("KUnit tests for native new-task scheduler publication");
MODULE_LICENSE("GPL");
