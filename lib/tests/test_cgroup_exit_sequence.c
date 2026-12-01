// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/cgroup-exit-sequence-rust.h>
#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/rcupdate.h>
#include <linux/sched.h>
#include <linux/sched/task.h>
#include <uapi/linux/wait.h>

#define CGROUP_EXIT_SEQ_WORKERS 4
#define CGROUP_EXIT_SEQ_TIMEOUT (5 * HZ)

struct cgroup_exit_seq_context {
	struct completion started;
};

struct cgroup_exit_seq_group_context {
	struct completion leader_started;
	struct completion worker_started;
	struct completion worker_done;
	struct completion leader_exit;
	struct completion worker_exit;
	pid_t worker_pid;
};

static int cgroup_exit_seq_worker(void *data)
{
	struct cgroup_exit_seq_context *context = data;

	complete(&context->started);
	while (!kthread_should_stop())
		schedule();

	return 0;
}

static int cgroup_exit_seq_group_worker(void *data)
{
	struct cgroup_exit_seq_group_context *context = data;

	complete(&context->worker_started);
	wait_for_completion(&context->worker_exit);
	kthread_complete_and_exit(&context->worker_done, 0);
}

static int cgroup_exit_seq_group_leader(void *data)
{
	struct cgroup_exit_seq_group_context *context = data;

	context->worker_pid =
		kernel_thread(cgroup_exit_seq_group_worker, context,
			      "cgroup-exit-group-worker",
			      CLONE_THREAD | CLONE_SIGHAND | CLONE_FS |
				      CLONE_FILES | SIGCHLD);
	complete(&context->leader_started);
	wait_for_completion(&context->leader_exit);
	kthread_exit(0);
}

#ifdef CONFIG_RUST_CGROUP_EXIT_SEQUENCE
struct cgroup_exit_seq_snapshot {
	u32 exit;
	u32 exit_callbacks;
	u32 dead;
	u32 deferred;
	u32 dead_sync;
	u32 dying_published;
	u32 release;
	u32 release_callbacks;
	u32 free;
	u32 free_list;
};

static void cgroup_exit_seq_snapshot(struct cgroup_exit_seq_snapshot *snapshot)
{
	snapshot->exit = rust_cgroup_exit_test_exit_count();
	snapshot->exit_callbacks = rust_cgroup_exit_test_exit_callback_count();
	snapshot->dead = rust_cgroup_exit_test_dead_count();
	snapshot->deferred = rust_cgroup_exit_test_deferred_count();
	snapshot->dead_sync = rust_cgroup_exit_test_dead_sync_count();
	snapshot->dying_published =
		rust_cgroup_exit_test_dying_published_count();
	snapshot->release = rust_cgroup_exit_test_release_count();
	snapshot->release_callbacks =
		rust_cgroup_exit_test_release_callback_count();
	snapshot->free = rust_cgroup_exit_test_free_count();
	snapshot->free_list = rust_cgroup_exit_test_free_list_count();
}

static bool
cgroup_exit_seq_complete(const struct cgroup_exit_seq_snapshot *before,
			 bool require_free_list)
{
	if (rust_cgroup_exit_test_exit_count() <= before->exit ||
	    rust_cgroup_exit_test_exit_callback_count() <=
		    before->exit_callbacks ||
	    rust_cgroup_exit_test_dead_count() <= before->dead ||
	    rust_cgroup_exit_test_dead_sync_count() <= before->dead_sync ||
	    rust_cgroup_exit_test_release_count() <= before->release ||
	    rust_cgroup_exit_test_release_callback_count() <=
		    before->release_callbacks ||
	    rust_cgroup_exit_test_free_count() <= before->free)
		return false;
	if (require_free_list &&
	    rust_cgroup_exit_test_free_list_count() <= before->free_list)
		return false;

#ifdef CONFIG_PREEMPT_RT
	if (rust_cgroup_exit_test_deferred_count() <= before->deferred)
		return false;
#endif
	return true;
}

static void cgroup_exit_seq_wait(struct kunit *test,
				 const struct cgroup_exit_seq_snapshot *before,
				 bool require_free_list)
{
	int round;

	for (round = 0; round < CGROUP_EXIT_SEQ_TIMEOUT; round++) {
		if (cgroup_exit_seq_complete(before, require_free_list))
			return;
		schedule_timeout_interruptible(1);
	}
	KUNIT_FAIL(test, "cgroup exit stages did not complete");
}

static bool
cgroup_exit_seq_wait_dying(struct kunit *test,
			   const struct cgroup_exit_seq_snapshot *before)
{
	int round;

	for (round = 0; round < CGROUP_EXIT_SEQ_TIMEOUT; round++) {
		if (rust_cgroup_exit_test_dying_published_count() >
		    before->dying_published)
			return true;
		schedule_timeout_interruptible(1);
	}

	return false;
}
#else
struct cgroup_exit_seq_snapshot {};

static void cgroup_exit_seq_snapshot(struct cgroup_exit_seq_snapshot *snapshot)
{
}

static void cgroup_exit_seq_wait(struct kunit *test,
				 const struct cgroup_exit_seq_snapshot *before,
				 bool require_free_list)
{
}

static bool
cgroup_exit_seq_wait_dying(struct kunit *test,
			   const struct cgroup_exit_seq_snapshot *before)
{
	return true;
}
#endif

static void cgroup_exit_seq_test_single(struct kunit *test)
{
	struct cgroup_exit_seq_snapshot before;
	struct cgroup_exit_seq_context context;
	struct task_struct *task;

	cgroup_exit_seq_snapshot(&before);
	init_completion(&context.started);
	task = kthread_run(cgroup_exit_seq_worker, &context,
			   "cgroup-exit-single");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	KUNIT_ASSERT_NE(test, 0UL,
			wait_for_completion_timeout(&context.started,
						    CGROUP_EXIT_SEQ_TIMEOUT));
	get_task_struct(task);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(task));
	rcu_barrier();
	cgroup_exit_seq_wait(test, &before, false);
}

static void cgroup_exit_seq_test_concurrent(struct kunit *test)
{
	struct cgroup_exit_seq_snapshot before;
	struct cgroup_exit_seq_context context[CGROUP_EXIT_SEQ_WORKERS];
	struct task_struct *tasks[CGROUP_EXIT_SEQ_WORKERS];
	unsigned long timeout;
	int i;

	cgroup_exit_seq_snapshot(&before);
	for (i = 0; i < CGROUP_EXIT_SEQ_WORKERS; i++) {
		init_completion(&context[i].started);
		tasks[i] = kthread_run(cgroup_exit_seq_worker, &context[i],
				       "cgroup-exit-%d", i);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}
	for (i = 0; i < CGROUP_EXIT_SEQ_WORKERS; i++) {
		timeout = wait_for_completion_timeout(&context[i].started,
						      CGROUP_EXIT_SEQ_TIMEOUT);
		KUNIT_EXPECT_NE(test, 0UL, timeout);
	}
	for (i = 0; i < CGROUP_EXIT_SEQ_WORKERS; i++) {
		get_task_struct(tasks[i]);
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[i]));
	}
	rcu_barrier();
	cgroup_exit_seq_wait(test, &before, false);
}

static void cgroup_exit_seq_test_thread_group(struct kunit *test)
{
	struct cgroup_exit_seq_snapshot before;
	struct cgroup_exit_seq_group_context context;
	pid_t leader_pid;
	long reaped = 0;
	unsigned long timeout;
	bool dying;
	int round;

	cgroup_exit_seq_snapshot(&before);
	init_completion(&context.leader_started);
	init_completion(&context.worker_started);
	init_completion(&context.worker_done);
	init_completion(&context.leader_exit);
	init_completion(&context.worker_exit);
	context.worker_pid = 0;

	leader_pid = kernel_thread(cgroup_exit_seq_group_leader, &context,
				   "cgroup-exit-group-leader",
				   CLONE_FS | CLONE_FILES | SIGCHLD);
	KUNIT_ASSERT_GT(test, leader_pid, 0);
	timeout = wait_for_completion_timeout(&context.leader_started,
					      CGROUP_EXIT_SEQ_TIMEOUT);
	KUNIT_ASSERT_NE(test, 0UL, timeout);
	KUNIT_EXPECT_GT(test, context.worker_pid, 0);
	if (context.worker_pid > 0) {
		timeout = wait_for_completion_timeout(&context.worker_started,
						      CGROUP_EXIT_SEQ_TIMEOUT);
		KUNIT_EXPECT_NE(test, 0UL, timeout);
	}

	complete(&context.leader_exit);
	dying = cgroup_exit_seq_wait_dying(test, &before);
	complete(&context.worker_exit);
	if (context.worker_pid > 0) {
		timeout = wait_for_completion_timeout(&context.worker_done,
						      CGROUP_EXIT_SEQ_TIMEOUT);
		KUNIT_EXPECT_NE(test, 0UL, timeout);
	}

	for (round = 0; round < CGROUP_EXIT_SEQ_TIMEOUT; round++) {
		reaped = kernel_wait4(leader_pid, NULL, WNOHANG, NULL);
		if (reaped == leader_pid || reaped == -ECHILD)
			break;
		if (reaped == -EINTR)
			reaped = 0;
		schedule_timeout_interruptible(1);
	}
	KUNIT_EXPECT_TRUE(test, reaped == leader_pid || reaped == -ECHILD);
	KUNIT_EXPECT_TRUE(test, dying);
	rcu_barrier();
	cgroup_exit_seq_wait(test, &before, true);
}

static struct kunit_case cgroup_exit_seq_test_cases[] = {
	KUNIT_CASE(cgroup_exit_seq_test_single),
	KUNIT_CASE(cgroup_exit_seq_test_concurrent),
	KUNIT_CASE(cgroup_exit_seq_test_thread_group),
	{}
};

static struct kunit_suite cgroup_exit_seq_test_suite = {
	.name = "cgroup_exit_sequence",
	.test_cases = cgroup_exit_seq_test_cases,
};

kunit_test_suite(cgroup_exit_seq_test_suite);

MODULE_DESCRIPTION("KUnit tests for native cgroup task exit sequencing");
MODULE_LICENSE("GPL");
