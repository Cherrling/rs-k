// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/rcupdate.h>
#include <linux/sched.h>
#include <linux/sched/task.h>
#include <linux/task-exit-orchestration-rust.h>

#define TASK_EXIT_ORCH_RESULT		73
#define TASK_EXIT_ORCH_WORKERS		4
#define TASK_EXIT_ORCH_TIMEOUT		(5 * HZ)

struct task_exit_orch_context {
	struct completion started;
};

static int task_exit_orch_worker(void *data)
{
	struct task_exit_orch_context *context = data;

	complete(&context->started);
	while (!kthread_should_stop())
		schedule();

	return TASK_EXIT_ORCH_RESULT;
}

#ifdef CONFIG_RUST_TASK_EXIT_ORCHESTRATION
static const u32 task_exit_orch_mandatory_stages[] = {
	RUST_TASK_EXIT_ORCH_STAGE_ENTRY,
	RUST_TASK_EXIT_ORCH_STAGE_CONTEXT,
	RUST_TASK_EXIT_ORCH_STAGE_KCOV,
	RUST_TASK_EXIT_ORCH_STAGE_KMSAN,
	RUST_TASK_EXIT_ORCH_STAGE_GROUP_SYNC,
	RUST_TASK_EXIT_ORCH_STAGE_PTRACE,
	RUST_TASK_EXIT_ORCH_STAGE_USER_EVENTS,
	RUST_TASK_EXIT_ORCH_STAGE_IO_URING,
	RUST_TASK_EXIT_ORCH_STAGE_MM_CID,
	RUST_TASK_EXIT_ORCH_STAGE_SIGNALS,
	RUST_TASK_EXIT_ORCH_STAGE_SECCOMP,
	RUST_TASK_EXIT_ORCH_STAGE_ACCOUNTING,
	RUST_TASK_EXIT_ORCH_STAGE_GROUP_DECIDED,
	RUST_TASK_EXIT_ORCH_STAGE_ACCT_COLLECT,
	RUST_TASK_EXIT_ORCH_STAGE_AUDIT,
	RUST_TASK_EXIT_ORCH_STAGE_EXIT_CODE,
	RUST_TASK_EXIT_ORCH_STAGE_TASKSTATS,
	RUST_TASK_EXIT_ORCH_STAGE_TRACE,
	RUST_TASK_EXIT_ORCH_STAGE_PERF,
	RUST_TASK_EXIT_ORCH_STAGE_UNWIND,
	RUST_TASK_EXIT_ORCH_STAGE_MM,
	RUST_TASK_EXIT_ORCH_STAGE_SEM,
	RUST_TASK_EXIT_ORCH_STAGE_SHM,
	RUST_TASK_EXIT_ORCH_STAGE_FILES,
	RUST_TASK_EXIT_ORCH_STAGE_FS,
	RUST_TASK_EXIT_ORCH_STAGE_NAMESPACES,
	RUST_TASK_EXIT_ORCH_STAGE_TASK_WORK,
	RUST_TASK_EXIT_ORCH_STAGE_THREAD,
	RUST_TASK_EXIT_ORCH_STAGE_AUTOGROUP,
	RUST_TASK_EXIT_ORCH_STAGE_CGROUP,
	RUST_TASK_EXIT_ORCH_STAGE_HW_BREAKPOINT,
	RUST_TASK_EXIT_ORCH_STAGE_TASKS_RCU_START,
	RUST_TASK_EXIT_ORCH_STAGE_NOTIFY,
	RUST_TASK_EXIT_ORCH_STAGE_PROC_CONNECTOR,
	RUST_TASK_EXIT_ORCH_STAGE_MEMPOLICY,
	RUST_TASK_EXIT_ORCH_STAGE_LOCK_CHECK,
	RUST_TASK_EXIT_ORCH_STAGE_STACK_ACCOUNT,
	RUST_TASK_EXIT_ORCH_STAGE_STACK_USAGE,
	RUST_TASK_EXIT_ORCH_STAGE_PREEMPT,
	RUST_TASK_EXIT_ORCH_STAGE_RCU,
	RUST_TASK_EXIT_ORCH_STAGE_TASKS_RCU_FINISH,
	RUST_TASK_EXIT_ORCH_STAGE_LOCKDEP,
	RUST_TASK_EXIT_ORCH_STAGE_DEAD,
};

struct task_exit_orch_snapshot {
	u32 entry;
	u32 dead;
	u32 stage[ARRAY_SIZE(task_exit_orch_mandatory_stages)];
};

static void task_exit_orch_snapshot(struct task_exit_orch_snapshot *snapshot)
{
	int i;

	snapshot->entry = rust_task_exit_orch_test_entry_count();
	snapshot->dead = rust_task_exit_orch_test_dead_count();
	for (i = 0; i < ARRAY_SIZE(snapshot->stage); i++)
		snapshot->stage[i] =
			rust_task_exit_orch_test_stage_count(
				task_exit_orch_mandatory_stages[i]);
}

static bool task_exit_orch_wait_dead(u32 before)
{
	unsigned long timeout = jiffies + TASK_EXIT_ORCH_TIMEOUT;

	while (time_before(jiffies, timeout)) {
		if (rust_task_exit_orch_test_dead_count() != before)
			return true;
		usleep_range(1000, 2000);
	}

	return false;
}

static void task_exit_orch_expect(struct kunit *test,
				  const struct task_exit_orch_snapshot *before)
{
	u32 observed;
	int i;

	KUNIT_EXPECT_GT(test, rust_task_exit_orch_test_entry_count(),
			before->entry);
	KUNIT_EXPECT_GT(test, rust_task_exit_orch_test_dead_count(),
			before->dead);
	for (i = 0; i < ARRAY_SIZE(before->stage); i++) {
		observed = rust_task_exit_orch_test_stage_count(
			task_exit_orch_mandatory_stages[i]);
		KUNIT_EXPECT_GT_MSG(test, observed, before->stage[i], "stage %u",
				    task_exit_orch_mandatory_stages[i]);
	}
}
#else
struct task_exit_orch_snapshot {
};

static void task_exit_orch_snapshot(
	struct task_exit_orch_snapshot *snapshot)
{
}

static void task_exit_orch_expect(
	struct kunit *test,
	const struct task_exit_orch_snapshot *before)
{
}
#endif

static void task_exit_orch_test_kthread(struct kunit *test)
{
	struct task_exit_orch_snapshot before;
	struct task_exit_orch_context context;
	struct task_struct *task;
	unsigned long timeout;

	task_exit_orch_snapshot(&before);
	init_completion(&context.started);
	task = kthread_run(task_exit_orch_worker, &context,
			   "task-exit-orch");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	timeout = wait_for_completion_timeout(&context.started,
					      TASK_EXIT_ORCH_TIMEOUT);
	KUNIT_ASSERT_NE(test, 0UL, timeout);
	get_task_struct(task);
	KUNIT_EXPECT_EQ(test, TASK_EXIT_ORCH_RESULT, kthread_stop_put(task));
#ifdef CONFIG_RUST_TASK_EXIT_ORCHESTRATION
	KUNIT_ASSERT_TRUE(test, task_exit_orch_wait_dead(before.dead));
#endif
	rcu_barrier();
	task_exit_orch_expect(test, &before);
}

static void task_exit_orch_test_concurrent(struct kunit *test)
{
	struct task_exit_orch_snapshot before;
	struct task_exit_orch_context context[TASK_EXIT_ORCH_WORKERS];
	struct task_struct *tasks[TASK_EXIT_ORCH_WORKERS];
	int i;

	task_exit_orch_snapshot(&before);
	for (i = 0; i < TASK_EXIT_ORCH_WORKERS; i++) {
		init_completion(&context[i].started);
		tasks[i] = kthread_run(task_exit_orch_worker, &context[i],
				       "task-exit-orch-%d", i);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}
	for (i = 0; i < TASK_EXIT_ORCH_WORKERS; i++) {
		KUNIT_EXPECT_NE(test, 0UL,
				wait_for_completion_timeout(
					&context[i].started,
					TASK_EXIT_ORCH_TIMEOUT));
	}
	for (i = 0; i < TASK_EXIT_ORCH_WORKERS; i++) {
		get_task_struct(tasks[i]);
		KUNIT_EXPECT_EQ(test, TASK_EXIT_ORCH_RESULT,
				kthread_stop_put(tasks[i]));
	}
#ifdef CONFIG_RUST_TASK_EXIT_ORCHESTRATION
	KUNIT_ASSERT_TRUE(test, task_exit_orch_wait_dead(before.dead));
#endif
	rcu_barrier();
	task_exit_orch_expect(test, &before);
}

static struct kunit_case task_exit_orch_test_cases[] = {
	KUNIT_CASE(task_exit_orch_test_kthread),
	KUNIT_CASE(task_exit_orch_test_concurrent),
	{}
};

static struct kunit_suite task_exit_orch_test_suite = {
	.name = "task_exit_orchestration",
	.test_cases = task_exit_orch_test_cases,
};

kunit_test_suite(task_exit_orch_test_suite);

MODULE_DESCRIPTION("KUnit tests for native task exit orchestration");
MODULE_LICENSE("GPL");
