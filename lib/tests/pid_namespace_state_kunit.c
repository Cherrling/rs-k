// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/err.h>
#include <linux/kthread.h>
#include <linux/pid-namespace-state-rust.h>
#include <linux/pid_namespace.h>
#include <linux/reboot.h>
#include <linux/sched.h>
#include <linux/smp.h>
#include <linux/user_namespace.h>

#define PID_NAMESPACE_WORKERS 4
#define PID_NAMESPACE_REPEATS 3
#define PID_NAMESPACE_FREE_RETRIES 100

struct pid_namespace_worker {
	struct completion started;
	struct pid_namespace *parent;
	atomic_t loops;
	atomic_t errors;
};

static int pid_namespace_worker_fn(void *data)
{
	struct pid_namespace_worker *worker = data;
	struct pid_namespace *ns;
	int round;

	for (round = 0; round < PID_NAMESPACE_REPEATS; round++) {
		ns = copy_pid_ns(CLONE_NEWPID, &init_user_ns, worker->parent);
		if (IS_ERR(ns)) {
			atomic_inc(&worker->errors);
			break;
		}
		if (ns->level != worker->parent->level + 1)
			atomic_inc(&worker->errors);
		if (ns->parent != worker->parent)
			atomic_inc(&worker->errors);
		put_pid_ns(ns);
		atomic_inc(&worker->loops);
	}
	complete(&worker->started);
	while (!kthread_should_stop())
		cond_resched();
	return 0;
}

static void pid_namespace_state_check_lifecycle(struct kunit *test,
						struct pid_namespace *ns,
						struct pid_namespace *parent)
{
	struct ns_common *common;

	KUNIT_ASSERT_FALSE(test, IS_ERR(ns));
	KUNIT_EXPECT_EQ(test, parent->level + 1, ns->level);
	KUNIT_EXPECT_PTR_EQ(test, parent, ns->parent);
	KUNIT_EXPECT_PTR_EQ(test, parent->user_ns, ns->user_ns);
	KUNIT_EXPECT_TRUE(test, pidns_is_ancestor(ns, parent));
	KUNIT_EXPECT_FALSE(test, pidns_is_ancestor(parent, ns));
	KUNIT_EXPECT_PTR_EQ(test, parent->user_ns,
			    pidns_operations.owner(&ns->ns));

	common = pidns_operations.get_parent(&ns->ns);
	KUNIT_EXPECT_FALSE(test, IS_ERR(common));
	KUNIT_EXPECT_PTR_EQ(test, &parent->ns, common);
	pidns_operations.put(common);

	common = pidns_operations.get(current);
	KUNIT_EXPECT_FALSE(test, IS_ERR_OR_NULL(common));
	KUNIT_EXPECT_PTR_EQ(test, &parent->ns, common);
	pidns_operations.put(common);

	common = pidns_for_children_operations.get(current);
	KUNIT_EXPECT_FALSE(test, IS_ERR_OR_NULL(common));
	KUNIT_EXPECT_PTR_EQ(test, &current->nsproxy->pid_ns_for_children->ns,
			    common);
	pidns_for_children_operations.put(common);
}

static void pid_namespace_state_real_lifecycle(struct kunit *test)
{
	struct pid_namespace *parent = task_active_pid_ns(current);
	struct pid_namespace *ns;

	ns = copy_pid_ns(CLONE_NEWPID, &init_user_ns, parent);
	pid_namespace_state_check_lifecycle(test, ns, parent);
	put_pid_ns(ns);
	msleep(20);
}

static void pid_namespace_state_concurrent(struct kunit *test)
{
	struct pid_namespace_worker workers[PID_NAMESPACE_WORKERS];
	struct task_struct *tasks[PID_NAMESPACE_WORKERS];
	struct pid_namespace *parent = task_active_pid_ns(current);
	unsigned int online = num_online_cpus();
	unsigned int cpu;
	int index;

	for (index = 0; index < PID_NAMESPACE_WORKERS; index++) {
		init_completion(&workers[index].started);
		workers[index].parent = parent;
		atomic_set(&workers[index].loops, 0);
		atomic_set(&workers[index].errors, 0);
		cpu = index % online;
		tasks[index] = kthread_create_on_cpu(pid_namespace_worker_fn,
						     &workers[index], cpu,
						     "pid-namespace-%u");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[index]);
	}

	for (index = 0; index < PID_NAMESPACE_WORKERS; index++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[index]));
	for (index = 0; index < PID_NAMESPACE_WORKERS; index++)
		wait_for_completion(&workers[index].started);
	for (index = 0; index < PID_NAMESPACE_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
		KUNIT_EXPECT_EQ(test, PID_NAMESPACE_REPEATS,
				atomic_read(&workers[index].loops));
	}
	for (index = 0; index < PID_NAMESPACE_WORKERS; index++)
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[index]));
	msleep(20);
}

static void pid_namespace_state_repeat(struct kunit *test)
{
	struct pid_namespace *parent = task_active_pid_ns(current);
	struct pid_namespace *ns;
	int round;

	for (round = 0; round < PID_NAMESPACE_REPEATS; round++) {
		ns = copy_pid_ns(CLONE_NEWPID, &init_user_ns, parent);
		pid_namespace_state_check_lifecycle(test, ns, parent);
		put_pid_ns(ns);
		msleep(20);
	}
}

static void pid_namespace_state_visibility_ancestry(struct kunit *test)
{
	struct pid_namespace *parent = task_active_pid_ns(current);
	struct pid_namespace *ns;
	struct pid_namespace *same;

	same = copy_pid_ns(0, &init_user_ns, parent);
	KUNIT_EXPECT_PTR_EQ(test, parent, same);
	put_pid_ns(same);

	ns = copy_pid_ns(CLONE_NEWPID, &init_user_ns, parent);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ns));
	KUNIT_EXPECT_TRUE(test, pidns_is_ancestor(ns, parent));
	KUNIT_EXPECT_FALSE(test, pidns_is_ancestor(parent, ns));
	KUNIT_EXPECT_PTR_EQ(test, parent->user_ns,
			    pidns_operations.owner(&ns->ns));
	KUNIT_EXPECT_EQ(test, 0,
			reboot_pid_ns(parent, LINUX_REBOOT_CMD_RESTART));
	put_pid_ns(ns);
	msleep(20);
}

#ifdef CONFIG_RUST_PID_NAMESPACE_STATE
static bool pid_namespace_state_wait_destroyed(u32 previous)
{
	int retry;

	for (retry = 0; retry < PID_NAMESPACE_FREE_RETRIES; retry++) {
		if (rust_pid_namespace_test_destroyed_count() > previous)
			return true;
		usleep_range(2000, 3000);
	}
	return false;
}

static u32 pid_namespace_state_complete_count(u32 entry)
{
	return rust_pid_namespace_test_count(
		entry, RUST_PID_NAMESPACE_TEST_STAGE_COMPLETE);
}

static void pid_namespace_state_direct_entries(struct kunit *test)
{
	static const u32 entries[] = {
		RUST_PID_NAMESPACE_TEST_ENTRY_CREATE_NAMESPACE,
		RUST_PID_NAMESPACE_TEST_ENTRY_DELAYED_FREE,
		RUST_PID_NAMESPACE_TEST_ENTRY_DESTROY_NAMESPACE,
		RUST_PID_NAMESPACE_TEST_ENTRY_DESTROY_WORK,
		RUST_PID_NAMESPACE_TEST_ENTRY_COPY,
		RUST_PID_NAMESPACE_TEST_ENTRY_PUT,
		RUST_PID_NAMESPACE_TEST_ENTRY_PROCESS_GET,
		RUST_PID_NAMESPACE_TEST_ENTRY_CHILDREN_GET,
		RUST_PID_NAMESPACE_TEST_ENTRY_ANCESTOR,
		RUST_PID_NAMESPACE_TEST_ENTRY_PARENT,
		RUST_PID_NAMESPACE_TEST_ENTRY_OWNER,
	};
	struct pid_namespace *parent = task_active_pid_ns(current);
	struct pid_namespace *ns;
	u32 i;

	rust_pid_namespace_test_scope(false);
	rust_pid_namespace_test_reset();
	rust_pid_namespace_test_capture(true);

	ns = copy_pid_ns(CLONE_NEWPID, &init_user_ns, parent);
	pid_namespace_state_check_lifecycle(test, ns, parent);
	put_pid_ns(ns);
	if (!pid_namespace_state_wait_destroyed(0))
		KUNIT_FAIL(test, "PID namespace was not freed");
	rust_pid_namespace_test_capture(false);

	for (i = 0; i < ARRAY_SIZE(entries); i++)
		KUNIT_EXPECT_GT_MSG(
			test, pid_namespace_state_complete_count(entries[i]), 0,
			"entry %u", entries[i]);
	KUNIT_EXPECT_EQ(test, 0, rust_pid_namespace_test_failure_count());
}

static void pid_namespace_state_copy_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, RUST_PID_NAMESPACE_TEST_COPY_SAME,
			rust_pid_namespace_test_copy_plan(0, false));
	KUNIT_EXPECT_EQ(test, RUST_PID_NAMESPACE_TEST_COPY_REJECT,
			rust_pid_namespace_test_copy_plan(CLONE_NEWPID, false));
	KUNIT_EXPECT_EQ(test, RUST_PID_NAMESPACE_TEST_COPY_CREATE,
			rust_pid_namespace_test_copy_plan(CLONE_NEWPID, true));
}

static void pid_namespace_state_install_reboot_plans(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, RUST_PID_NAMESPACE_TEST_INSTALL_BAD_NEW_CAP,
			rust_pid_namespace_test_install_plan(false, true,
							     true));
	KUNIT_EXPECT_EQ(test, RUST_PID_NAMESPACE_TEST_INSTALL_BAD_CRED_CAP,
			rust_pid_namespace_test_install_plan(true, false,
							     true));
	KUNIT_EXPECT_EQ(test, RUST_PID_NAMESPACE_TEST_INSTALL_BAD_ANCESTOR,
			rust_pid_namespace_test_install_plan(true, true,
							     false));
	KUNIT_EXPECT_EQ(test, RUST_PID_NAMESPACE_TEST_INSTALL_OK,
			rust_pid_namespace_test_install_plan(true, true, true));

	KUNIT_EXPECT_EQ(test, RUST_PID_NAMESPACE_TEST_REBOOT_NOOP,
			rust_pid_namespace_test_reboot_plan(
				true, LINUX_REBOOT_CMD_RESTART2));
	KUNIT_EXPECT_EQ(test, RUST_PID_NAMESPACE_TEST_REBOOT_RESTART,
			rust_pid_namespace_test_reboot_plan(
				false, LINUX_REBOOT_CMD_RESTART));
	KUNIT_EXPECT_EQ(test, RUST_PID_NAMESPACE_TEST_REBOOT_RESTART,
			rust_pid_namespace_test_reboot_plan(
				false, LINUX_REBOOT_CMD_RESTART2));
	KUNIT_EXPECT_EQ(test, RUST_PID_NAMESPACE_TEST_REBOOT_HALT,
			rust_pid_namespace_test_reboot_plan(
				false, LINUX_REBOOT_CMD_HALT));
	KUNIT_EXPECT_EQ(test, RUST_PID_NAMESPACE_TEST_REBOOT_HALT,
			rust_pid_namespace_test_reboot_plan(
				false, LINUX_REBOOT_CMD_POWER_OFF));
	KUNIT_EXPECT_EQ(test, RUST_PID_NAMESPACE_TEST_REBOOT_INVALID,
			rust_pid_namespace_test_reboot_plan(false, -1));
}

static void pid_namespace_state_direct_rollback(struct kunit *test)
{
	struct pid_namespace *ns;
	u32 count;

	rust_pid_namespace_test_scope(true);
	rust_pid_namespace_test_reset();
	rust_pid_namespace_test_fail_next(
		RUST_PID_NAMESPACE_TEST_ENTRY_CREATE_NAMESPACE,
		RUST_PID_NAMESPACE_TEST_STAGE_PROGRESS);
	rust_pid_namespace_test_capture(true);
	ns = create_pid_namespace(&init_user_ns, &init_pid_ns);
	rust_pid_namespace_test_capture(false);
	KUNIT_EXPECT_TRUE(test, IS_ERR(ns));
	KUNIT_EXPECT_EQ(test, 1, rust_pid_namespace_test_failure_count());
	count = rust_pid_namespace_test_count(
		RUST_PID_NAMESPACE_TEST_ENTRY_CREATE_NAMESPACE,
		RUST_PID_NAMESPACE_TEST_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);

	rust_pid_namespace_test_reset();
	rust_pid_namespace_test_fail_next(
		RUST_PID_NAMESPACE_TEST_ENTRY_COPY,
		RUST_PID_NAMESPACE_TEST_STAGE_PROGRESS);
	rust_pid_namespace_test_capture(true);
	ns = copy_pid_ns(CLONE_NEWPID, NULL, NULL);
	rust_pid_namespace_test_capture(false);
	KUNIT_EXPECT_TRUE(test, IS_ERR(ns));
	KUNIT_EXPECT_EQ(test, 1, rust_pid_namespace_test_failure_count());
	count = rust_pid_namespace_test_count(
		RUST_PID_NAMESPACE_TEST_ENTRY_COPY,
		RUST_PID_NAMESPACE_TEST_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);
}

static void pid_namespace_state_failure_matrix(struct kunit *test)
{
	u32 entry;
	u32 stage;
	u32 count;

	rust_pid_namespace_test_scope(true);
	for (entry = RUST_PID_NAMESPACE_TEST_ENTRY_CREATE_NAMESPACE;
	     entry <= RUST_PID_NAMESPACE_TEST_ENTRY_COUNT; entry++) {
		for (stage = RUST_PID_NAMESPACE_TEST_STAGE_ENTRY;
		     stage <= RUST_PID_NAMESPACE_TEST_STAGE_PROGRESS; stage++) {
			rust_pid_namespace_test_reset();
			KUNIT_EXPECT_TRUE(
				test, rust_pid_namespace_test_state_clear());
			rust_pid_namespace_test_fail_next(entry, stage);
			KUNIT_EXPECT_FALSE(
				test, rust_pid_namespace_test_state_clear());
			rust_pid_namespace_test_exercise(entry);

			KUNIT_EXPECT_EQ(
				test, 1,
				rust_pid_namespace_test_failure_count());
			count = rust_pid_namespace_test_count(
				entry, RUST_PID_NAMESPACE_TEST_STAGE_ENTRY);
			KUNIT_EXPECT_GT(test, count, 0);
			count = rust_pid_namespace_test_count(
				entry, RUST_PID_NAMESPACE_TEST_STAGE_ROLLBACK);
			KUNIT_EXPECT_GT(test, count, 0);
			count = rust_pid_namespace_test_count(
				entry, RUST_PID_NAMESPACE_TEST_STAGE_COMPLETE);
			KUNIT_EXPECT_EQ(test, 0, count);
		}
	}
}

static void pid_namespace_state_stage_order(struct kunit *test)
{
	u32 entry;
	u32 count;

	rust_pid_namespace_test_scope(true);
	rust_pid_namespace_test_reset();
	rust_pid_namespace_test_observe_all();
	for (entry = RUST_PID_NAMESPACE_TEST_ENTRY_CREATE_NAMESPACE;
	     entry <= RUST_PID_NAMESPACE_TEST_ENTRY_COUNT; entry++) {
		count = rust_pid_namespace_test_count(
			entry, RUST_PID_NAMESPACE_TEST_STAGE_ENTRY);
		KUNIT_EXPECT_GT(test, count, 0);
		count = rust_pid_namespace_test_count(
			entry, RUST_PID_NAMESPACE_TEST_STAGE_PROGRESS);
		KUNIT_EXPECT_GT(test, count, 0);
		count = rust_pid_namespace_test_count(
			entry, RUST_PID_NAMESPACE_TEST_STAGE_COMPLETE);
		KUNIT_EXPECT_GT(test, count, 0);
		count = rust_pid_namespace_test_count(
			entry, RUST_PID_NAMESPACE_TEST_STAGE_ROLLBACK);
		KUNIT_EXPECT_EQ(test, 0, count);
	}
	KUNIT_EXPECT_EQ(test, 0, rust_pid_namespace_test_failure_count());
}

static void pid_namespace_state_deferred_destroy(struct kunit *test)
{
	struct pid_namespace *parent = task_active_pid_ns(current);
	struct pid_namespace *ns;

	rust_pid_namespace_test_scope(false);
	rust_pid_namespace_test_reset();
	ns = copy_pid_ns(CLONE_NEWPID, &init_user_ns, parent);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ns));
	put_pid_ns(ns);
	KUNIT_EXPECT_TRUE(test, pid_namespace_state_wait_destroyed(0));
}

static void pid_namespace_state_direct_proc_callbacks(struct kunit *test)
{
	struct pid_namespace *parent = task_active_pid_ns(current);
	struct ns_common *common;
	struct pid_namespace *ns;

	rust_pid_namespace_test_scope(false);
	rust_pid_namespace_test_reset();
	rust_pid_namespace_test_capture(true);

	ns = copy_pid_ns(CLONE_NEWPID, &init_user_ns, parent);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ns));
	common = pidns_get(current);
	KUNIT_EXPECT_FALSE(test, IS_ERR_OR_NULL(common));
	pidns_put(common);
	common = pidns_for_children_get(current);
	KUNIT_EXPECT_FALSE(test, IS_ERR_OR_NULL(common));
	pidns_put(common);
	common = pidns_get_parent(&ns->ns);
	KUNIT_EXPECT_FALSE(test, IS_ERR_OR_NULL(common));
	pidns_put(common);
	KUNIT_EXPECT_PTR_EQ(test, parent->user_ns, pidns_owner(&ns->ns));
	KUNIT_EXPECT_TRUE(test, pidns_is_ancestor(ns, parent));
	put_pid_ns(ns);
	rust_pid_namespace_test_capture(false);

	KUNIT_EXPECT_GT(test,
			pid_namespace_state_complete_count(
				RUST_PID_NAMESPACE_TEST_ENTRY_PROCESS_GET),
			0);
	KUNIT_EXPECT_GT(test,
			pid_namespace_state_complete_count(
				RUST_PID_NAMESPACE_TEST_ENTRY_CHILDREN_GET),
			0);
	KUNIT_EXPECT_GT(test,
			pid_namespace_state_complete_count(
				RUST_PID_NAMESPACE_TEST_ENTRY_PROC_PUT),
			0);
	KUNIT_EXPECT_GT(test,
			pid_namespace_state_complete_count(
				RUST_PID_NAMESPACE_TEST_ENTRY_PARENT),
			0);
	KUNIT_EXPECT_GT(test,
			pid_namespace_state_complete_count(
				RUST_PID_NAMESPACE_TEST_ENTRY_OWNER),
			0);
}
#endif

static struct kunit_case pid_namespace_state_cases[] = {
	KUNIT_CASE(pid_namespace_state_real_lifecycle),
	KUNIT_CASE(pid_namespace_state_concurrent),
	KUNIT_CASE(pid_namespace_state_repeat),
	KUNIT_CASE(pid_namespace_state_visibility_ancestry),
#ifdef CONFIG_RUST_PID_NAMESPACE_STATE
	KUNIT_CASE(pid_namespace_state_direct_entries),
	KUNIT_CASE(pid_namespace_state_copy_plan),
	KUNIT_CASE(pid_namespace_state_install_reboot_plans),
	KUNIT_CASE(pid_namespace_state_direct_rollback),
	KUNIT_CASE(pid_namespace_state_failure_matrix),
	KUNIT_CASE(pid_namespace_state_stage_order),
	KUNIT_CASE(pid_namespace_state_deferred_destroy),
	KUNIT_CASE(pid_namespace_state_direct_proc_callbacks),
#endif
	{}
};

static struct kunit_suite pid_namespace_state_suite = {
	.name = "pid_namespace_state",
	.test_cases = pid_namespace_state_cases,
};

kunit_test_suite(pid_namespace_state_suite);
