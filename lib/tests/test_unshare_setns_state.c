// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/cred.h>
#include <linux/err.h>
#include <linux/file.h>
#include <linux/fs.h>
#include <linux/nsfs.h>
#include <linux/nsproxy.h>
#include <linux/path.h>
#include <linux/proc_ns.h>
#include <linux/sched/signal.h>
#include <linux/sched/task.h>
#include <linux/signal.h>
#include <linux/string.h>
#include <linux/unshare-setns-state-rust.h>
#include <linux/utsname.h>

#define UNSHARE_SETNS_TEST_WORKERS 4
#define UNSHARE_SETNS_TEST_TIMEOUT (5 * HZ)

struct unshare_setns_target {
	struct completion ready;
	struct completion release;
	struct file *file;
	struct uts_namespace *ns;
	int ret;
};

struct unshare_setns_probe {
	struct file *file;
	struct uts_namespace *ns;
	int ret;
};

struct unshare_probe {
	struct mnt_namespace *old_ns;
	struct mnt_namespace *new_ns;
	int ret;
};

static void unshare_setns_test_wait_child(struct kunit *test, pid_t pid,
					  int expected)
{
	int status = 0;

	KUNIT_ASSERT_EQ(test, pid, kernel_wait(pid, &status));
	KUNIT_ASSERT_EQ(test, expected, status);
}

static int unshare_setns_test_target_exec(void *data)
{
	struct unshare_setns_target *target = data;
	struct path path;

	target->ret = ksys_unshare(CLONE_NEWUTS);
	if (!target->ret && current->nsproxy)
		target->ns = current->nsproxy->uts_ns;
	if (!target->ret && target->ns) {
		target->ret = ns_get_path(&path, current, &utsns_operations);
		if (!target->ret) {
			target->file = kernel_file_open(&path, O_RDONLY,
							current_cred());
			path_put(&path);
			if (IS_ERR(target->file))
				target->ret = PTR_ERR(target->file);
		}
	} else if (!target->ret) {
		target->ret = -EINVAL;
	}

	complete(&target->ready);
	wait_for_completion(&target->release);
	if (!IS_ERR_OR_NULL(target->file))
		fput(target->file);
	do_exit(0);
	return 0;
}

static pid_t
unshare_setns_test_start_target(struct kunit *test,
				struct unshare_setns_target *target)
{
	pid_t pid;

	memset(target, 0, sizeof(*target));
	init_completion(&target->ready);
	init_completion(&target->release);
	kernel_sigaction(SIGCHLD, SIG_DFL);
	pid = user_mode_thread(unshare_setns_test_target_exec, target, SIGCHLD);
	KUNIT_ASSERT_GT(test, pid, 0);
	KUNIT_ASSERT_GT(test,
			wait_for_completion_timeout(&target->ready,
						    UNSHARE_SETNS_TEST_TIMEOUT),
			0);
	KUNIT_EXPECT_EQ(test, 0, target->ret);
	KUNIT_ASSERT_NOT_NULL(test, target->ns);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(target->file));
	return pid;
}

static void unshare_setns_test_stop_target(struct kunit *test, pid_t pid,
					   struct unshare_setns_target *target)
{
	complete(&target->release);
	unshare_setns_test_wait_child(test, pid, 0);
}

static int unshare_setns_test_probe_exec(void *data)
{
	struct unshare_setns_probe *probe = data;

	probe->ret = ksys_setns(probe->file, CLONE_NEWUTS);
	if (current->nsproxy)
		probe->ns = current->nsproxy->uts_ns;
	do_exit(0);
	return 0;
}

static int unshare_setns_test_unshare_exec(void *data)
{
	struct unshare_probe *probe = data;

	probe->old_ns = current->nsproxy->mnt_ns;
	probe->ret = ksys_unshare(CLONE_NEWNS);
	if (current->nsproxy)
		probe->new_ns = current->nsproxy->mnt_ns;
	do_exit(0);
	return 0;
}

static void unshare_setns_test_flags_and_noop(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, -EINVAL, check_setns_flags(0));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			check_setns_flags(CLONE_NEWNS | CLONE_VM));
	KUNIT_EXPECT_EQ(test, 0, check_setns_flags(CLONE_NEWNS));
	KUNIT_EXPECT_EQ(test, 0, ksys_unshare(0));
}

static void unshare_setns_test_unshare(struct kunit *test)
{
	struct unshare_probe probe = {};
	pid_t pid;
	int status = 0;

	kernel_sigaction(SIGCHLD, SIG_DFL);
	pid = user_mode_thread(unshare_setns_test_unshare_exec, &probe,
			       SIGCHLD);
	KUNIT_ASSERT_GT(test, pid, 0);
	KUNIT_ASSERT_EQ(test, pid, kernel_wait(pid, &status));
	KUNIT_EXPECT_EQ(test, 0, status);
	KUNIT_EXPECT_EQ(test, 0, probe.ret);
	KUNIT_ASSERT_NOT_NULL(test, probe.old_ns);
	KUNIT_ASSERT_NOT_NULL(test, probe.new_ns);
	KUNIT_EXPECT_PTR_NE(test, probe.old_ns, probe.new_ns);
}

static void unshare_setns_test_setns(struct kunit *test)
{
	struct unshare_setns_target target;
	struct unshare_setns_probe probe = {};
	pid_t target_pid;
	pid_t probe_pid;
	int status = 0;

	target_pid = unshare_setns_test_start_target(test, &target);
	probe.file = target.file;
	kernel_sigaction(SIGCHLD, SIG_DFL);
	probe_pid = user_mode_thread(unshare_setns_test_probe_exec, &probe,
				     SIGCHLD);
	KUNIT_ASSERT_GT(test, probe_pid, 0);
	KUNIT_ASSERT_EQ(test, probe_pid, kernel_wait(probe_pid, &status));
	KUNIT_EXPECT_EQ(test, 0, status);
	KUNIT_EXPECT_EQ(test, 0, probe.ret);
	KUNIT_EXPECT_PTR_EQ(test, target.ns, probe.ns);
	unshare_setns_test_stop_target(test, target_pid, &target);
}

static void unshare_setns_test_concurrent(struct kunit *test)
{
	struct unshare_setns_target target;
	struct unshare_setns_probe probes[UNSHARE_SETNS_TEST_WORKERS] = {};
	pid_t pids[UNSHARE_SETNS_TEST_WORKERS];
	pid_t target_pid;
	int status = 0;
	int index;

	target_pid = unshare_setns_test_start_target(test, &target);
	for (index = 0; index < UNSHARE_SETNS_TEST_WORKERS; index++) {
		probes[index].file = target.file;
		kernel_sigaction(SIGCHLD, SIG_DFL);
		pids[index] = user_mode_thread(unshare_setns_test_probe_exec,
					       &probes[index], SIGCHLD);
		KUNIT_ASSERT_GT(test, pids[index], 0);
	}

	for (index = 0; index < UNSHARE_SETNS_TEST_WORKERS; index++) {
		status = 0;
		KUNIT_EXPECT_EQ(test, pids[index],
				kernel_wait(pids[index], &status));
		KUNIT_EXPECT_EQ(test, 0, status);
		KUNIT_EXPECT_EQ(test, 0, probes[index].ret);
		KUNIT_EXPECT_PTR_EQ(test, target.ns, probes[index].ns);
	}
	unshare_setns_test_stop_target(test, target_pid, &target);
}

#ifdef CONFIG_RUST_UNSHARE_SETNS_STATE
static void unshare_setns_test_failure_stage(struct kunit *test, u32 stage)
{
	rust_unshare_setns_test_reset();
	rust_unshare_setns_test_fail_next(stage);
	KUNIT_EXPECT_EQ_MSG(test, -ENOMEM,
			    rust_unshare_setns_test_simulate_failure(stage),
			    "stage %u", stage);
	KUNIT_EXPECT_EQ_MSG(test, 1U, rust_unshare_setns_test_failure_count(),
			    "stage %u", stage);
	KUNIT_EXPECT_GT_MSG(test, rust_unshare_setns_test_count(stage), 0,
			    "stage %u", stage);
}

static void unshare_setns_test_failure(struct kunit *test)
{
	static const u32 unshare_stages[] = {
		RUST_UNSHARE_SETNS_TEST_UNSHARE_ENTRY,
		RUST_UNSHARE_SETNS_TEST_UNSHARE_FLAGS,
		RUST_UNSHARE_SETNS_TEST_UNSHARE_FS,
		RUST_UNSHARE_SETNS_TEST_UNSHARE_FD,
		RUST_UNSHARE_SETNS_TEST_UNSHARE_NSPROXY,
	};
	struct unshare_setns_target target;
	pid_t target_pid;
	unsigned int count;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(unshare_stages); index++) {
		rust_unshare_setns_test_reset();
		rust_unshare_setns_test_fail_next(unshare_stages[index]);
		KUNIT_EXPECT_EQ_MSG(test, -ENOMEM, ksys_unshare(CLONE_NEWNS),
				    "unshare stage %u", unshare_stages[index]);
		count = rust_unshare_setns_test_count(unshare_stages[index]);
		KUNIT_EXPECT_GT_MSG(test, count, 0, "unshare stage %u",
				    unshare_stages[index]);
	}

	target_pid = unshare_setns_test_start_target(test, &target);
	for (index = RUST_UNSHARE_SETNS_TEST_SETNS_ENTRY;
	     index < RUST_UNSHARE_SETNS_TEST_SETNS_COMMIT_CRED; index++) {
		if (index == RUST_UNSHARE_SETNS_TEST_SETNS_FLAGS ||
		    index == RUST_UNSHARE_SETNS_TEST_SETNS_VALIDATE_TARGET)
			continue;
		rust_unshare_setns_test_reset();
		rust_unshare_setns_test_fail_next(index);
		KUNIT_EXPECT_EQ_MSG(test, -ENOMEM,
				    ksys_setns(target.file, CLONE_NEWUTS),
				    "setns stage %u", index);
		KUNIT_EXPECT_GT_MSG(test, rust_unshare_setns_test_count(index),
				    0, "setns stage %u", index);
	}
	unshare_setns_test_stop_target(test, target_pid, &target);

	for (index = 0; index < RUST_UNSHARE_SETNS_TEST_STAGE_COUNT; index++)
		unshare_setns_test_failure_stage(test, index);
}
#endif

static struct kunit_case unshare_setns_test_cases[] = {
	KUNIT_CASE(unshare_setns_test_flags_and_noop),
	KUNIT_CASE(unshare_setns_test_unshare),
	KUNIT_CASE(unshare_setns_test_setns),
	KUNIT_CASE(unshare_setns_test_concurrent),
#ifdef CONFIG_RUST_UNSHARE_SETNS_STATE
	KUNIT_CASE(unshare_setns_test_failure),
#endif
	{}
};

static struct kunit_suite unshare_setns_test_suite = {
	.name = "unshare_setns_state",
	.test_cases = unshare_setns_test_cases,
};

kunit_test_suite(unshare_setns_test_suite);

MODULE_DESCRIPTION("KUnit tests for native unshare and setns state");
MODULE_LICENSE("GPL");
