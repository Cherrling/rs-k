// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/fdtable.h>
#include <linux/filter.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/prctl.h>
#include <linux/sched.h>
#include <linux/seccomp-filter-state-rust.h>
#include <linux/seccomp.h>
#include <linux/uaccess.h>

#define SECCOMP_TEST_WORKERS 4
#define SECCOMP_TEST_ROUNDS 8
#define SECCOMP_TEST_TIMEOUT (5 * HZ)

struct seccomp_test_worker {
	struct completion done;
	struct mm_struct *mm;
	void __user *filter;
	long first;
	long duplicate;
	int fd;
	atomic_t errors;
	unsigned int index;
};

struct seccomp_test_strict_worker {
	struct completion done;
	long first;
	long second;
	long mode;
#ifdef TIF_NOTSC
	bool notsc;
#endif
};

static void __user *seccomp_test_filter_map(struct kunit *test, u32 action)
{
	struct sock_fprog fprog;
	struct sock_filter insn = {
		.code = BPF_RET | BPF_K,
		.k = action,
	};
	void __user *address;
	size_t insn_offset = sizeof(fprog);
	unsigned long mapped;

	mapped = kunit_vm_mmap(test, NULL, 0, PAGE_SIZE, PROT_READ | PROT_WRITE,
			       MAP_ANONYMOUS | MAP_PRIVATE, 0);
	KUNIT_ASSERT_NE(test, 0, mapped);
	address = (void __user *)mapped;

	fprog.len = 1;
	fprog.filter = (struct sock_filter __user *)((char __user *)address +
						     insn_offset);
	KUNIT_ASSERT_EQ(test, 0, copy_to_user(address, &fprog, sizeof(fprog)));
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user(fprog.filter, &insn, sizeof(insn)));
	return address;
}

static void __user *seccomp_test_empty_filter_map(struct kunit *test)
{
	struct sock_fprog fprog = {};
	void __user *address;
	unsigned long mapped;

	mapped = kunit_vm_mmap(test, NULL, 0, PAGE_SIZE, PROT_READ | PROT_WRITE,
			       MAP_ANONYMOUS | MAP_PRIVATE, 0);
	KUNIT_ASSERT_NE(test, 0, mapped);
	address = (void __user *)mapped;
	KUNIT_ASSERT_EQ(test, 0, copy_to_user(address, &fprog, sizeof(fprog)));
	return address;
}

static void seccomp_test_operation_admission(struct kunit *test)
{
	void __user *empty;

	KUNIT_EXPECT_EQ(test, -EINVAL,
			prctl_set_seccomp(SECCOMP_MODE_DISABLED, NULL));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			prctl_set_seccomp(SECCOMP_MODE_FILTER + 1, NULL));
	KUNIT_EXPECT_EQ(test, -EFAULT,
			prctl_set_seccomp(SECCOMP_MODE_FILTER, NULL));

	empty = seccomp_test_empty_filter_map(test);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			prctl_set_seccomp(SECCOMP_MODE_FILTER, empty));

#ifdef CONFIG_RUST_SECCOMP_FILTER_STATE
	void __user *filter;

	filter = seccomp_test_filter_map(test, SECCOMP_RET_ALLOW);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			do_seccomp(SECCOMP_SET_MODE_STRICT, 1, NULL));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			do_seccomp(SECCOMP_SET_MODE_STRICT, 0, filter));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			do_seccomp(SECCOMP_SET_MODE_FILTER, BIT(31), filter));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			do_seccomp(SECCOMP_SET_MODE_FILTER,
				   SECCOMP_FILTER_FLAG_TSYNC |
					   SECCOMP_FILTER_FLAG_NEW_LISTENER,
				   filter));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			do_seccomp(SECCOMP_SET_MODE_FILTER,
				   SECCOMP_FILTER_FLAG_WAIT_KILLABLE_RECV,
				   filter));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			do_seccomp(SECCOMP_GET_ACTION_AVAIL, 1, filter));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			do_seccomp(SECCOMP_GET_NOTIF_SIZES, 1, filter));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			do_seccomp(SECCOMP_GET_NOTIF_SIZES + 1, 0, filter));
#endif
}

static void seccomp_test_filter_install(struct kunit *test)
{
	void __user *filter;
	long ret;

	filter = seccomp_test_filter_map(test, SECCOMP_RET_ALLOW);
#ifdef CONFIG_RUST_SECCOMP_FILTER_STATE
	ret = do_seccomp(SECCOMP_SET_MODE_FILTER, SECCOMP_FILTER_FLAG_LOG,
			 filter);
#else
	ret = prctl_set_seccomp(SECCOMP_MODE_FILTER, filter);
#endif
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, SECCOMP_MODE_FILTER, prctl_get_seccomp());

#ifdef CONFIG_RUST_SECCOMP_FILTER_STATE
	KUNIT_EXPECT_EQ(test, 0,
			do_seccomp(SECCOMP_SET_MODE_FILTER,
				   SECCOMP_FILTER_FLAG_TSYNC |
					   SECCOMP_FILTER_FLAG_TSYNC_ESRCH,
				   filter));
	KUNIT_EXPECT_EQ(test, 0,
			do_seccomp(SECCOMP_SET_MODE_FILTER,
				   SECCOMP_FILTER_FLAG_LOG |
					   SECCOMP_FILTER_FLAG_SPEC_ALLOW,
				   filter));
#else
	KUNIT_EXPECT_EQ(test, 0,
			prctl_set_seccomp(SECCOMP_MODE_FILTER, filter));
#endif
}

static int seccomp_test_strict_worker(void *data)
{
	struct seccomp_test_strict_worker *worker = data;

	worker->first = prctl_set_seccomp(SECCOMP_MODE_STRICT, NULL);
	worker->second = prctl_set_seccomp(SECCOMP_MODE_STRICT, NULL);
	worker->mode = prctl_get_seccomp();
#ifdef TIF_NOTSC
	worker->notsc = test_thread_flag(TIF_NOTSC);
#endif
	complete(&worker->done);
	return 0;
}

static void seccomp_test_strict_mode(struct kunit *test)
{
	struct seccomp_test_strict_worker worker;
	struct task_struct *task;

	memset(&worker, 0, sizeof(worker));
	init_completion(&worker.done);
	task = kthread_run(seccomp_test_strict_worker, &worker,
			   "seccomp-strict-test");
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(task));
	get_task_struct(task);

	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&worker.done, SECCOMP_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(task));
	KUNIT_EXPECT_EQ(test, 0, worker.first);
	KUNIT_EXPECT_EQ(test, 0, worker.second);
	KUNIT_EXPECT_EQ(test, SECCOMP_MODE_STRICT, worker.mode);
#ifdef TIF_NOTSC
	KUNIT_EXPECT_TRUE(test, worker.notsc);
#endif
}

static int seccomp_test_concurrent_worker(void *data)
{
	struct seccomp_test_worker *worker = data;
	unsigned int round;

	kthread_use_mm(worker->mm);
	for (round = 0; round < SECCOMP_TEST_ROUNDS; round++) {
#ifdef CONFIG_RUST_SECCOMP_FILTER_STATE
		unsigned int flags = round & 1 ? SECCOMP_FILTER_FLAG_TSYNC :
						 SECCOMP_FILTER_FLAG_LOG;

		if (do_seccomp(SECCOMP_SET_MODE_FILTER, flags, worker->filter))
			atomic_inc(&worker->errors);
#else
		if (prctl_set_seccomp(SECCOMP_MODE_FILTER, worker->filter))
			atomic_inc(&worker->errors);
#endif
	}
	kthread_unuse_mm(worker->mm);
	complete(&worker->done);
	return 0;
}

static void seccomp_test_concurrent(struct kunit *test)
{
	struct seccomp_test_worker workers[SECCOMP_TEST_WORKERS];
	struct task_struct *tasks[SECCOMP_TEST_WORKERS];
	void __user *filter;
	struct mm_struct *mm;
	bool timed_out = false;
	int index;

	filter = seccomp_test_filter_map(test, SECCOMP_RET_ALLOW);
	mm = current->mm;
	KUNIT_ASSERT_NOT_NULL(test, mm);
	mmget(mm);

	memset(workers, 0, sizeof(workers));
	for (index = 0; index < SECCOMP_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].index = index;
		workers[index].mm = mm;
		workers[index].filter = filter;
		tasks[index] = kthread_run(seccomp_test_concurrent_worker,
					   &workers[index], "seccomp-state-%d",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < SECCOMP_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 SECCOMP_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < SECCOMP_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	mmput(mm);
}

#ifdef CONFIG_RUST_SECCOMP_FILTER_STATE
static int seccomp_test_listener_worker(void *data)
{
	struct seccomp_test_worker *worker = data;

	kthread_use_mm(worker->mm);
	worker->first =
		do_seccomp(SECCOMP_SET_MODE_FILTER,
			   SECCOMP_FILTER_FLAG_NEW_LISTENER |
				   SECCOMP_FILTER_FLAG_WAIT_KILLABLE_RECV,
			   worker->filter);
	worker->fd = worker->first;
	worker->duplicate = do_seccomp(SECCOMP_SET_MODE_FILTER,
				       SECCOMP_FILTER_FLAG_NEW_LISTENER,
				       worker->filter);
	if (worker->fd >= 0)
		close_fd(worker->fd);
	kthread_unuse_mm(worker->mm);
	complete(&worker->done);
	return 0;
}

static void seccomp_test_native_controls(struct kunit *test)
{
	struct seccomp_test_worker listener;
	struct task_struct *listener_task;
	unsigned int stage;
	void __user *user_notif;
	struct mm_struct *mm;
	int result;

	KUNIT_EXPECT_EQ(
		test, RUST_SECCOMP_TEST_ACTION_ERRNO_CLASS,
		rust_seccomp_filter_state_test_classify(SECCOMP_RET_ERRNO));
	KUNIT_EXPECT_EQ(
		test, RUST_SECCOMP_TEST_ACTION_TRAP_CLASS,
		rust_seccomp_filter_state_test_classify(SECCOMP_RET_TRAP));
	KUNIT_EXPECT_EQ(
		test, RUST_SECCOMP_TEST_ACTION_TRACE_CLASS,
		rust_seccomp_filter_state_test_classify(SECCOMP_RET_TRACE));
	KUNIT_EXPECT_EQ(test, RUST_SECCOMP_TEST_ACTION_USER_NOTIF_CLASS,
			rust_seccomp_filter_state_test_classify(
				SECCOMP_RET_USER_NOTIF));
	KUNIT_EXPECT_EQ(
		test, RUST_SECCOMP_TEST_ACTION_LOG_CLASS,
		rust_seccomp_filter_state_test_classify(SECCOMP_RET_LOG));
	KUNIT_EXPECT_EQ(
		test, RUST_SECCOMP_TEST_ACTION_ALLOW_CLASS,
		rust_seccomp_filter_state_test_classify(SECCOMP_RET_ALLOW));
	KUNIT_EXPECT_EQ(test, RUST_SECCOMP_TEST_ACTION_KILL_CLASS,
			rust_seccomp_filter_state_test_classify(
				SECCOMP_RET_KILL_THREAD));
	KUNIT_EXPECT_EQ(test, RUST_SECCOMP_TEST_ACTION_KILL_CLASS,
			rust_seccomp_filter_state_test_classify(
				SECCOMP_RET_KILL_PROCESS));
	KUNIT_EXPECT_EQ(test, RUST_SECCOMP_TEST_ACTION_KILL_CLASS,
			rust_seccomp_filter_state_test_classify(0x12340000));

	KUNIT_EXPECT_EQ(test, 1U,
			rust_seccomp_filter_state_test_filter_data(1));
	KUNIT_EXPECT_EQ(
		test, MAX_ERRNO,
		rust_seccomp_filter_state_test_filter_data(MAX_ERRNO + 100));

	user_notif = seccomp_test_filter_map(test, SECCOMP_RET_USER_NOTIF);
	mm = current->mm;
	KUNIT_ASSERT_NOT_NULL(test, mm);
	mmget(mm);
	memset(&listener, 0, sizeof(listener));
	init_completion(&listener.done);
	listener.mm = mm;
	listener.filter = user_notif;
	listener.fd = -1;
	listener_task = kthread_run(seccomp_test_listener_worker, &listener,
				    "seccomp-listener-test");
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(listener_task));
	get_task_struct(listener_task);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&listener.done, SECCOMP_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(listener_task));
	KUNIT_EXPECT_GE(test, listener.first, 0);
	KUNIT_EXPECT_EQ(test, listener.first, listener.fd);
	KUNIT_EXPECT_EQ(test, -EBUSY, listener.duplicate);
	mmput(mm);

	for (stage = 0; stage < RUST_SECCOMP_TEST_STAGE_COUNT; stage++) {
		rust_seccomp_filter_state_test_reset();
		rust_seccomp_filter_state_test_fail_next(stage);
		result = rust_seccomp_filter_state_test_simulate_failure(stage);
		KUNIT_EXPECT_EQ_MSG(test, -ENOMEM, result, "stage %u", stage);
		KUNIT_EXPECT_EQ_MSG(
			test, 1U,
			rust_seccomp_filter_state_test_failure_count(),
			"stage %u", stage);
		KUNIT_EXPECT_GT_MSG(test,
				    rust_seccomp_filter_state_test_count(stage),
				    0, "stage %u", stage);
	}
}
#endif

static struct kunit_case seccomp_test_cases[] = {
	KUNIT_CASE(seccomp_test_operation_admission),
	KUNIT_CASE(seccomp_test_strict_mode),
	KUNIT_CASE(seccomp_test_filter_install),
	KUNIT_CASE(seccomp_test_concurrent),
#ifdef CONFIG_RUST_SECCOMP_FILTER_STATE
	KUNIT_CASE(seccomp_test_native_controls),
#endif
	{}
};

static struct kunit_suite seccomp_test_suite = {
	.name = "seccomp_filter_state",
	.test_cases = seccomp_test_cases,
};

kunit_test_suite(seccomp_test_suite);
