// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/atomic.h>
#include <linux/capability.h>
#include <linux/completion.h>
#include <linux/cred.h>
#include <linux/err.h>
#include <linux/fs_struct.h>
#include <linux/nsproxy.h>
#include <linux/proc_ns.h>
#include <linux/rcupdate.h>
#include <linux/sched/signal.h>
#include <linux/sched/task.h>
#include <linux/securebits.h>
#include <linux/signal.h>
#include <linux/user_namespace.h>
#include <linux/user-namespace-state-rust.h>
#include <linux/workqueue.h>

#define USER_NS_TEST_WORKERS 4
#define USER_NS_TEST_WORKER_EXIT_BASE (0x60 << 8)
#define USER_NS_TEST_RELEASE_RETRIES 1000

struct user_ns_test_cred {
	struct cred *cred;
};

struct user_ns_test_worker {
	struct cred *cred;
	int parent_level;
	int ret;
	int level;
	unsigned int owner;
	unsigned long flags;
};

struct user_ns_test_create_job {
	struct completion done;
	struct cred *cred;
	int ret;
};

struct user_ns_test_install_job {
	struct completion done;
	struct user_namespace *child;
	int ret;
	bool valid;
};

struct user_ns_test_unshare_job {
	struct completion done;
	int ret;
	int parent_level;
	int level;
	unsigned int owner;
	unsigned long flags;
};

#ifdef CONFIG_RUST_USER_NAMESPACE_STATE
static u32 user_ns_test_count(u32 stage)
{
	return rust_user_namespace_test_count(stage);
}

static int user_ns_test_simulate_failure(u32 stage)
{
	return rust_user_namespace_test_simulate_failure(stage);
}
#endif

static long user_ns_test_ucount(void)
{
	struct ucounts *ucounts = current_cred()->ucounts;

	return atomic_long_read(&ucounts->ucount[UCOUNT_USER_NAMESPACES]);
}

static void user_ns_test_flush(void)
{
	rcu_barrier();
	flush_workqueue(system_wq);
}

static bool user_ns_test_wait_ucount(long expected)
{
	int index;

	for (index = 0; index < USER_NS_TEST_RELEASE_RETRIES; index++) {
		if (user_ns_test_ucount() == expected)
			return true;
		schedule_timeout_uninterruptible(1);
	}
	return false;
}

static void user_ns_test_abort(void *data)
{
	struct user_ns_test_cred *holder = data;

	if (!holder->cred)
		return;
	abort_creds(holder->cred);
	holder->cred = NULL;
	user_ns_test_flush();
}

static struct user_ns_test_cred *user_ns_test_prepare(struct kunit *test)
{
	struct user_ns_test_cred *holder;

	holder = kunit_kzalloc(test, sizeof(*holder), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, holder);
	holder->cred = prepare_creds();
	KUNIT_ASSERT_NOT_NULL(test, holder->cred);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, user_ns_test_abort, holder));
	return holder;
}

static int user_ns_test_create_exec(void *data)
{
	struct user_ns_test_create_job *job = data;

	job->ret = create_user_ns(job->cred);
	complete(&job->done);
	do_exit(0);
	return 0;
}

static int user_ns_test_run_create(struct kunit *test, struct cred *cred)
{
	struct user_ns_test_create_job job = {
		.cred = cred,
	};
	pid_t pid;
	int status;

	init_completion(&job.done);
	kernel_sigaction(SIGCHLD, SIG_DFL);
	pid = user_mode_thread(user_ns_test_create_exec, &job, SIGCHLD);
	KUNIT_ASSERT_GT(test, pid, 0);
	KUNIT_ASSERT_GT(test, wait_for_completion_timeout(&job.done, 5 * HZ),
			0);
	status = 0;
	KUNIT_ASSERT_EQ(test, pid, kernel_wait(pid, &status));
	KUNIT_EXPECT_EQ(test, 0, status);
	return job.ret;
}

static void user_ns_test_check_parent(struct kunit *test,
				      struct user_namespace *parent,
				      struct user_namespace *child)
{
	unsigned long expected;
	int index;

	KUNIT_ASSERT_NOT_NULL(test, parent);
	KUNIT_ASSERT_NOT_NULL(test, child);
	KUNIT_EXPECT_PTR_EQ(test, parent, child->parent);
	KUNIT_EXPECT_EQ(test, parent->level + 1, child->level);
	KUNIT_EXPECT_PTR_EQ(test, &userns_operations, child->ns.ops);
	KUNIT_EXPECT_GE(test, ns_ref_read(child), 1);
	KUNIT_EXPECT_NOT_NULL(test, child->ucounts);
	KUNIT_EXPECT_EQ(test, parent->flags, child->flags);
	for (index = 0; index < UCOUNT_RLIMIT_COUNTS; index++) {
		switch (index) {
		case UCOUNT_RLIMIT_NPROC:
			expected = rlimit(RLIMIT_NPROC);
			break;
		case UCOUNT_RLIMIT_MSGQUEUE:
			expected = rlimit(RLIMIT_MSGQUEUE);
			break;
		case UCOUNT_RLIMIT_SIGPENDING:
			expected = rlimit(RLIMIT_SIGPENDING);
			break;
		case UCOUNT_RLIMIT_MEMLOCK:
			expected = rlimit(RLIMIT_MEMLOCK);
			break;
		default:
			KUNIT_FAIL(test, "unexpected rlimit class");
			return;
		}
		if (index == UCOUNT_RLIMIT_NPROC &&
		    uid_eq(current_uid(), GLOBAL_ROOT_UID) &&
		    current_user_ns() == &init_user_ns)
			expected = RLIM_INFINITY;
		expected = min_t(unsigned long, expected, LONG_MAX);
		KUNIT_EXPECT_EQ(test, expected,
				get_userns_rlimit_max(child, index));
	}
#ifdef CONFIG_SYSCTL
	KUNIT_EXPECT_NOT_NULL(test, child->sysctls);
#endif
}

static void user_ns_test_create(struct kunit *test)
{
	struct user_ns_test_cred *holder;
	struct user_namespace *parent;
	struct user_namespace *child;
	struct cred *cred;
	unsigned int old_securebits;
	unsigned int securebits;
	bool inheritable_empty;
	bool ambient_empty;
	bool permitted_full;
	bool effective_full;
	bool bounding_full;
	long before;
	int ret;

	before = user_ns_test_ucount();
	parent = current_user_ns();
	holder = user_ns_test_prepare(test);
	cred = holder->cred;
	old_securebits = cred->securebits;
	cred->securebits = old_securebits | SECURE_NOROOT |
			   SECBIT_EXEC_RESTRICT_FILE |
			   SECBIT_EXEC_DENY_INTERACTIVE_LOCKED;

	ret = user_ns_test_run_create(test, cred);
	KUNIT_ASSERT_EQ(test, 0, ret);
	child = cred->user_ns;
	user_ns_test_check_parent(test, parent, child);
	KUNIT_EXPECT_EQ(test, cred->euid.val, child->owner.val);
	KUNIT_EXPECT_EQ(test, cred->egid.val, child->group.val);
	KUNIT_EXPECT_EQ(test, before + 1, user_ns_test_ucount());
	KUNIT_EXPECT_PTR_EQ(test, child->ucounts->ns, parent);

	securebits = SECUREBITS_DEFAULT |
		     (cred->securebits &
		      (SECURE_ALL_UNPRIVILEGED | SECURE_ALL_UNPRIVILEGED << 1));
	KUNIT_EXPECT_EQ(test, securebits, cred->securebits);
	inheritable_empty =
		cap_issubset(cred->cap_inheritable, CAP_EMPTY_SET) &&
		cap_issubset(CAP_EMPTY_SET, cred->cap_inheritable);
	ambient_empty = cap_issubset(cred->cap_ambient, CAP_EMPTY_SET) &&
			cap_issubset(CAP_EMPTY_SET, cred->cap_ambient);
	permitted_full = cap_issubset(CAP_FULL_SET, cred->cap_permitted) &&
			 cap_issubset(cred->cap_permitted, CAP_FULL_SET);
	effective_full = cap_issubset(CAP_FULL_SET, cred->cap_effective) &&
			 cap_issubset(cred->cap_effective, CAP_FULL_SET);
	bounding_full = cap_issubset(CAP_FULL_SET, cred->cap_bset) &&
			cap_issubset(cred->cap_bset, CAP_FULL_SET);
	KUNIT_EXPECT_TRUE(test, inheritable_empty);
	KUNIT_EXPECT_TRUE(test, ambient_empty);
	KUNIT_EXPECT_TRUE(test, permitted_full);
	KUNIT_EXPECT_TRUE(test, effective_full);
	KUNIT_EXPECT_TRUE(test, bounding_full);
#ifdef CONFIG_KEYS
	KUNIT_EXPECT_NULL(test, cred->request_key_auth);
#endif
	KUNIT_EXPECT_EQ(test, 1, atomic_long_read(&cred->usage));
	KUNIT_EXPECT_EQ(test, 1, ns_ref_read(child));

	user_ns_test_abort(holder);
	KUNIT_EXPECT_TRUE(test, user_ns_test_wait_ucount(before));
#ifdef CONFIG_RUST_USER_NAMESPACE_STATE
	KUNIT_EXPECT_GE(test,
			user_ns_test_count(RUST_USER_NS_TEST_RELEASE_QUOTA), 1);
#endif
}

static int user_ns_test_install_exec(void *data)
{
	struct user_ns_test_install_job *job = data;
	struct user_namespace *parent = current_user_ns();
	struct cred *cred = prepare_creds();
	struct nsset set = {};
	int same;

	if (!cred) {
		job->ret = -ENOMEM;
		goto out;
	}
	set.flags = CLONE_NEWUSER;
	set.cred = cred;
	same = userns_operations.install(&set, &parent->ns);
	job->ret = userns_operations.install(&set, &job->child->ns);
	job->valid = same == -EINVAL && job->ret == 0 &&
		     cred->user_ns == job->child &&
		     cred->ucounts->ns == job->child;
	abort_creds(cred);
out:
	complete(&job->done);
	do_exit(0);
	return 0;
}

static int user_ns_test_unshare_exec(void *data)
{
	struct user_ns_test_unshare_job *job = data;
	struct user_namespace *parent = current_user_ns();
	struct cred *cred = NULL;

	job->parent_level = parent->level;
	job->ret = unshare_userns(CLONE_NEWUSER, &cred);
	if (!job->ret && cred) {
		job->level = cred->user_ns->level;
		job->owner = cred->user_ns->owner.val;
		job->flags = cred->user_ns->flags;
		abort_creds(cred);
	}
	complete(&job->done);
	do_exit(0);
	return 0;
}

static void user_ns_test_unshare_callbacks(struct kunit *test)
{
	struct user_ns_test_cred *child_holder;
	struct user_namespace *child;
	struct user_namespace *parent;
	struct ns_common *owner;
	struct ns_common *current_common;
	struct ns_common *provided;
	struct cred *cred = NULL;
	void *sentinel = (void *)0x1;
	int ret;

	cred = sentinel;
	ret = unshare_userns(0, &cred);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_PTR_EQ(test, sentinel, cred);

	parent = current_user_ns();
	child_holder = user_ns_test_prepare(test);
	ret = user_ns_test_run_create(test, child_holder->cred);
	KUNIT_ASSERT_EQ(test, 0, ret);
	child = child_holder->cred->user_ns;
	user_ns_test_check_parent(test, parent, child);

	provided = &child->ns;
	KUNIT_EXPECT_PTR_EQ(test, parent, userns_operations.owner(provided));

	owner = userns_operations.get_parent(provided);
	KUNIT_ASSERT_FALSE(test, IS_ERR(owner));
	KUNIT_EXPECT_PTR_EQ(test, parent, to_user_ns(owner));
	userns_operations.put(owner);

	current_common = userns_operations.get(current);
	KUNIT_ASSERT_NOT_NULL(test, current_common);
	KUNIT_EXPECT_PTR_EQ(test, parent, to_user_ns(current_common));
	userns_operations.put(current_common);

	{
		struct user_ns_test_install_job job = {
			.child = child,
		};
		pid_t pid;
		int status;

		init_completion(&job.done);
		kernel_sigaction(SIGCHLD, SIG_DFL);
		pid = user_mode_thread(user_ns_test_install_exec, &job,
				       SIGCHLD);
		KUNIT_ASSERT_GT(test, pid, 0);
		KUNIT_ASSERT_GT(test,
				wait_for_completion_timeout(&job.done, 5 * HZ),
				0);
		status = 0;
		KUNIT_ASSERT_EQ(test, pid, kernel_wait(pid, &status));
		KUNIT_EXPECT_EQ(test, 0, status);
		KUNIT_EXPECT_EQ(test, 0, job.ret);
		KUNIT_EXPECT_TRUE(test, job.valid);
	}

	{
		struct user_ns_test_unshare_job job = {};
		pid_t pid;
		int status;

		init_completion(&job.done);
		kernel_sigaction(SIGCHLD, SIG_DFL);
		pid = user_mode_thread(user_ns_test_unshare_exec, &job,
				       SIGCHLD);
		KUNIT_ASSERT_GT(test, pid, 0);
		KUNIT_ASSERT_GT(test,
				wait_for_completion_timeout(&job.done, 5 * HZ),
				0);
		status = 0;
		KUNIT_ASSERT_EQ(test, pid, kernel_wait(pid, &status));
		KUNIT_EXPECT_EQ(test, 0, status);
		KUNIT_EXPECT_EQ(test, 0, job.ret);
		KUNIT_EXPECT_EQ(test, job.parent_level + 1, job.level);
		KUNIT_EXPECT_EQ(test, parent->level, job.parent_level);
	}
}

static int user_ns_test_worker_exec(void *data)
{
	struct user_ns_test_worker *worker = data;
	struct user_namespace *parent;

	parent = current_user_ns();
	worker->ret = unshare_userns(CLONE_NEWUSER, &worker->cred);
	worker->parent_level = parent->level;
	if (!worker->ret && worker->cred) {
		worker->level = worker->cred->user_ns->level;
		worker->owner = worker->cred->user_ns->owner.val;
		worker->flags = worker->cred->user_ns->flags;
		abort_creds(worker->cred);
		worker->cred = NULL;
	}
	user_ns_test_flush();
	do_exit(USER_NS_TEST_WORKER_EXIT_BASE +
		(worker->ret == 0 && worker->level == worker->parent_level + 1 ?
			 0 :
			 1));
	return 0;
}

static void user_ns_test_concurrent(struct kunit *test)
{
	struct user_ns_test_worker workers[USER_NS_TEST_WORKERS] = {};
	pid_t pids[USER_NS_TEST_WORKERS];
	int status;
	int index;

	for (index = 0; index < USER_NS_TEST_WORKERS; index++) {
		kernel_sigaction(SIGCHLD, SIG_DFL);
		pids[index] = user_mode_thread(user_ns_test_worker_exec,
					       &workers[index], SIGCHLD);
		KUNIT_ASSERT_GT(test, pids[index], 0);
	}

	for (index = 0; index < USER_NS_TEST_WORKERS; index++) {
		status = -1;
		KUNIT_EXPECT_EQ(test, pids[index],
				kernel_wait(pids[index], &status));
		KUNIT_EXPECT_EQ(test, USER_NS_TEST_WORKER_EXIT_BASE, status);
		KUNIT_EXPECT_EQ(test, 0, workers[index].ret);
		KUNIT_EXPECT_EQ(test, workers[index].parent_level + 1,
				workers[index].level);
		KUNIT_EXPECT_EQ(test, current_euid().val, workers[index].owner);
		KUNIT_EXPECT_EQ(test, current_user_ns()->flags,
				workers[index].flags);
	}
	user_ns_test_flush();
}

#ifdef CONFIG_RUST_USER_NAMESPACE_STATE
static void user_ns_test_failure_stage(struct kunit *test, u32 stage)
{
	struct user_ns_test_cred *holder;
	struct user_namespace *parent;
	u32 failures;
	long before;
	int ret;

	before = user_ns_test_ucount();
	parent = current_user_ns();
	rust_user_namespace_test_reset();
	rust_user_namespace_test_fail_next(stage);
	holder = user_ns_test_prepare(test);

	ret = user_ns_test_run_create(test, holder->cred);
	KUNIT_EXPECT_EQ_MSG(test, -ENOMEM, ret, "stage %u", stage);
	KUNIT_EXPECT_PTR_EQ_MSG(test, parent, holder->cred->user_ns, "stage %u",
				stage);
	KUNIT_EXPECT_GT_MSG(test, user_ns_test_count(stage), 0, "stage %u",
			    stage);
	failures = rust_user_namespace_test_failure_count();
	KUNIT_EXPECT_GT_MSG(test, failures, 0, "stage %u", stage);
	KUNIT_EXPECT_EQ_MSG(test, before, user_ns_test_ucount(), "stage %u",
			    stage);
	user_ns_test_abort(holder);
	KUNIT_EXPECT_TRUE_MSG(test, user_ns_test_wait_ucount(before),
			      "stage %u", stage);
}

static void user_ns_test_failure(struct kunit *test)
{
	u32 stage;

	for (stage = 0; stage < RUST_USER_NS_TEST_RELEASE_ENTRY; stage++) {
		if (stage == RUST_USER_NS_TEST_PUBLISH ||
		    stage == RUST_USER_NS_TEST_COMPLETE)
			continue;
		user_ns_test_failure_stage(test, stage);
	}

	for (stage = 0; stage < RUST_USER_NS_TEST_STAGE_COUNT; stage++) {
		rust_user_namespace_test_reset();
		rust_user_namespace_test_fail_next(stage);
		KUNIT_EXPECT_EQ_MSG(test, -ENOMEM,
				    user_ns_test_simulate_failure(stage),
				    "stage %u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1U,
				    rust_user_namespace_test_failure_count(),
				    "stage %u", stage);
		KUNIT_EXPECT_GT_MSG(test, user_ns_test_count(stage), 0,
				    "stage %u", stage);
	}
}
#endif

static struct kunit_case user_ns_test_cases[] = {
	KUNIT_CASE(user_ns_test_create),
	KUNIT_CASE(user_ns_test_unshare_callbacks),
	KUNIT_CASE(user_ns_test_concurrent),
#ifdef CONFIG_RUST_USER_NAMESPACE_STATE
	KUNIT_CASE(user_ns_test_failure),
#endif
	{}
};

static struct kunit_suite user_ns_test_suite = {
	.name = "user_namespace_state",
	.test_cases = user_ns_test_cases,
};

kunit_test_suite(user_ns_test_suite);

MODULE_DESCRIPTION("KUnit tests for native user namespace state");
MODULE_LICENSE("GPL");
