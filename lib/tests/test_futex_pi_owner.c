// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/futex.h>
#include <linux/futex-rust.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/sched.h>
#include <linux/sched/task.h>
#include <linux/signal.h>
#include <uapi/linux/futex.h>

#define FUTEX_PI_OWNER_TEST_REPEATS 8
#define FUTEX_PI_OWNER_TEST_TIMEOUT (2 * HZ)
#define FUTEX_PI_OWNER_TEST_POLL_MS 5
#define FUTEX_PI_OWNER_TEST_PI_TIMEOUT_NS (2 * NSEC_PER_SEC)

struct futex_pi_owner_test_owner {
	struct completion started;
	struct completion release;
	struct completion done;
	struct mm_struct *mm;
	u32 __user *uaddr;
	int lock_ret;
	int unlock_ret;
};

struct futex_pi_owner_test_owner_runner {
	struct completion done;
	struct futex_pi_owner_test_owner owner;
	int wait_retval;
	int status;
};

struct futex_pi_owner_test_waiter {
	struct completion entered;
	struct completion done;
	struct mm_struct *mm;
	u32 __user *uaddr;
	ktime_t timeout;
	int ret;
	int unlock_ret;
};

static unsigned long futex_pi_owner_test_map(struct kunit *test, u32 value)
{
	unsigned long address;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	address = kunit_vm_mmap(test, NULL, 0, PAGE_SIZE,
				PROT_READ | PROT_WRITE,
				MAP_PRIVATE | MAP_ANONYMOUS, 0);
	KUNIT_ASSERT_NE(test, 0, address);
	KUNIT_ASSERT_EQ(test, 0, put_user(value, (u32 __user *)address));

	return address;
}

static int futex_pi_owner_test_owner_fn(void *data)
{
	struct futex_pi_owner_test_owner *owner = data;

	owner->lock_ret = do_futex(owner->uaddr,
				   FUTEX_TRYLOCK_PI | FUTEX_PRIVATE_FLAG, 0,
				   NULL, NULL, 0, 0);
	complete(&owner->started);
	wait_for_completion(&owner->release);
	if (!owner->lock_ret)
		owner->unlock_ret = do_futex(
			owner->uaddr, FUTEX_UNLOCK_PI | FUTEX_PRIVATE_FLAG, 0,
			NULL, NULL, 0, 0);
	complete(&owner->done);
	do_exit(0);

	return 0;
}

static int futex_pi_owner_test_owner_runner_fn(void *data)
{
	struct futex_pi_owner_test_owner_runner *runner = data;
	pid_t pid;

	kthread_use_mm(runner->owner.mm);
	kernel_sigaction(SIGCHLD, SIG_DFL);
	pid = user_mode_thread(futex_pi_owner_test_owner_fn, &runner->owner,
			       SIGCHLD);
	if (pid > 0)
		runner->wait_retval = kernel_wait(pid, &runner->status);
	else
		runner->wait_retval = pid;
	kernel_sigaction(SIGCHLD, SIG_IGN);
	kthread_unuse_mm(runner->owner.mm);

	complete(&runner->done);
	while (!kthread_should_stop())
		schedule();

	return 0;
}

static int futex_pi_owner_test_waiter_fn(void *data)
{
	struct futex_pi_owner_test_waiter *waiter = data;

	kthread_use_mm(waiter->mm);
	complete(&waiter->entered);
	waiter->ret = do_futex(waiter->uaddr,
			       FUTEX_LOCK_PI | FUTEX_PRIVATE_FLAG, 0,
			       &waiter->timeout, NULL, 0, 0);
	if (!waiter->ret)
		waiter->unlock_ret = do_futex(
			waiter->uaddr, FUTEX_UNLOCK_PI | FUTEX_PRIVATE_FLAG, 0,
			NULL, NULL, 0, 0);
	complete(&waiter->done);
	kthread_unuse_mm(waiter->mm);

	while (!kthread_should_stop())
		schedule();

	return 0;
}

static int futex_pi_owner_test_kthread_fn(void *data)
{
	while (!kthread_should_stop())
		schedule();

	return 0;
}

static struct task_struct *
futex_pi_owner_test_start_owner(struct kunit *test,
				struct futex_pi_owner_test_owner_runner *runner,
				unsigned long address)
{
	struct task_struct *task;

	memset(runner, 0, sizeof(*runner));
	init_completion(&runner->done);
	init_completion(&runner->owner.started);
	init_completion(&runner->owner.release);
	init_completion(&runner->owner.done);
	runner->owner.mm = current->mm;
	runner->owner.uaddr = (u32 __user *)address;
	task = kthread_run(futex_pi_owner_test_owner_runner_fn, runner,
			   "futex-pi-owner");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);

	return task;
}

static struct task_struct *
futex_pi_owner_test_start_waiter(struct kunit *test,
				 struct futex_pi_owner_test_waiter *waiter,
				 unsigned long address)
{
	struct task_struct *task;

	memset(waiter, 0, sizeof(*waiter));
	init_completion(&waiter->entered);
	init_completion(&waiter->done);
	waiter->mm = current->mm;
	waiter->uaddr = (u32 __user *)address;
	waiter->timeout = ktime_get_real() + FUTEX_PI_OWNER_TEST_PI_TIMEOUT_NS;
	task = kthread_run(futex_pi_owner_test_waiter_fn, waiter,
			   "futex-pi-waiter");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	KUNIT_ASSERT_TRUE(
		test, wait_for_completion_timeout(&waiter->entered,
						  FUTEX_PI_OWNER_TEST_TIMEOUT));

	return task;
}

static void futex_pi_owner_test_wait_owner_started(
	struct kunit *test, struct futex_pi_owner_test_owner_runner *runner)
{
	KUNIT_ASSERT_TRUE(
		test, wait_for_completion_timeout(&runner->owner.started,
						  FUTEX_PI_OWNER_TEST_TIMEOUT));
	KUNIT_ASSERT_EQ(test, 0, runner->owner.lock_ret);
}

static void futex_pi_owner_test_finish_owner(
	struct kunit *test, struct task_struct *task,
	struct futex_pi_owner_test_owner_runner *runner)
{
	complete(&runner->owner.release);
	KUNIT_EXPECT_TRUE(
		test, wait_for_completion_timeout(&runner->owner.done,
						  FUTEX_PI_OWNER_TEST_TIMEOUT));
	KUNIT_EXPECT_TRUE(
		test, wait_for_completion_timeout(&runner->done,
						  FUTEX_PI_OWNER_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 0, runner->owner.unlock_ret);
	KUNIT_EXPECT_GT(test, runner->wait_retval, 0);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(task));
}

static bool futex_pi_owner_test_wait_waiters(unsigned long address)
{
	unsigned long deadline = jiffies + FUTEX_PI_OWNER_TEST_TIMEOUT;

	do {
		u32 value;

		if (!get_user(value, (u32 __user *)address) &&
		    value & FUTEX_WAITERS)
			return true;
		msleep(FUTEX_PI_OWNER_TEST_POLL_MS);
	} while (time_before(jiffies, deadline));

	return false;
}

static void futex_pi_owner_test_stop_waiters(struct kunit *test,
					     struct task_struct **tasks,
					     unsigned int count)
{
	unsigned int index;

	for (index = 0; index < count; index++)
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[index]));
}

static void futex_pi_owner_test_lock_unlock(struct kunit *test)
{
	unsigned long address;
	u32 value;

	address = futex_pi_owner_test_map(test, 0);
	KUNIT_EXPECT_EQ(test, 0,
			do_futex((u32 __user *)address,
				 FUTEX_LOCK_PI | FUTEX_PRIVATE_FLAG, 0, NULL,
				 NULL, 0, 0));
	KUNIT_EXPECT_EQ(test, 0, get_user(value, (u32 __user *)address));
	KUNIT_EXPECT_EQ(test, task_pid_vnr(current), value & FUTEX_TID_MASK);
	KUNIT_EXPECT_EQ(test, 0,
			do_futex((u32 __user *)address,
				 FUTEX_UNLOCK_PI | FUTEX_PRIVATE_FLAG, 0, NULL,
				 NULL, 0, 0));
	KUNIT_EXPECT_EQ(test, 0, get_user(value, (u32 __user *)address));
	KUNIT_EXPECT_EQ(test, 0, value);
}

static void futex_pi_owner_test_deadlock(struct kunit *test)
{
	unsigned long address;

	address = futex_pi_owner_test_map(test, task_pid_vnr(current));
	KUNIT_EXPECT_EQ(test, -EDEADLK,
			do_futex((u32 __user *)address,
				 FUTEX_LOCK_PI | FUTEX_PRIVATE_FLAG, 0, NULL,
				 NULL, 0, 0));
}

static void futex_pi_owner_test_missing_owner(struct kunit *test)
{
	unsigned long address;

	address = futex_pi_owner_test_map(test,
					  (FUTEX_TID_MASK - 1) | FUTEX_WAITERS);
	KUNIT_EXPECT_EQ(test, -ESRCH,
			do_futex((u32 __user *)address,
				 FUTEX_LOCK_PI | FUTEX_PRIVATE_FLAG, 0, NULL,
				 NULL, 0, 0));
}

static void futex_pi_owner_test_kthread_owner(struct kunit *test)
{
	struct task_struct *task;
	unsigned long address;

	task = kthread_run(futex_pi_owner_test_kthread_fn, NULL,
			   "futex-pi-kthread-owner");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	address = futex_pi_owner_test_map(test,
					  task_pid_vnr(task) | FUTEX_WAITERS);
	KUNIT_EXPECT_EQ(test, -EPERM,
			do_futex((u32 __user *)address,
				 FUTEX_LOCK_PI | FUTEX_PRIVATE_FLAG, 0, NULL,
				 NULL, 0, 0));
	kthread_stop(task);
}

static void futex_pi_owner_test_trylock_contended(struct kunit *test)
{
	struct futex_pi_owner_test_owner_runner runner;
	struct task_struct *task;
	unsigned long address;

	address = futex_pi_owner_test_map(test, 0);
	task = futex_pi_owner_test_start_owner(test, &runner, address);
	futex_pi_owner_test_wait_owner_started(test, &runner);
	KUNIT_EXPECT_EQ(test, -EWOULDBLOCK,
			do_futex((u32 __user *)address,
				 FUTEX_TRYLOCK_PI | FUTEX_PRIVATE_FLAG, 0, NULL,
				 NULL, 0, 0));
	futex_pi_owner_test_finish_owner(test, task, &runner);
}

static void futex_pi_owner_test_first_waiter(struct kunit *test)
{
	struct futex_pi_owner_test_owner_runner runner;
	struct futex_pi_owner_test_waiter waiter;
	struct task_struct *owner_task;
	struct task_struct *waiter_task;
	unsigned long address;

	address = futex_pi_owner_test_map(test, 0);
	owner_task = futex_pi_owner_test_start_owner(test, &runner, address);
	futex_pi_owner_test_wait_owner_started(test, &runner);
#ifdef CONFIG_RUST_FUTEX_PI_OWNER
	rust_futex_pi_owner_test_reset();
#endif
	waiter_task = futex_pi_owner_test_start_waiter(test, &waiter, address);
#ifdef CONFIG_RUST_FUTEX_PI_OWNER
	KUNIT_ASSERT_TRUE_MSG(
		test, futex_pi_owner_test_wait_waiters(address),
		"waiter ret=%d entries=%u owner=%u state=%u exit=%u attach=%u",
		waiter.ret,
		rust_futex_pi_owner_test_count(RUST_FUTEX_PI_OWNER_STAGE_ENTRY),
		rust_futex_pi_owner_test_count(
			RUST_FUTEX_PI_OWNER_STAGE_OWNER_LOOKUP),
		rust_futex_pi_owner_test_count(
			RUST_FUTEX_PI_OWNER_STAGE_OWNER_STATE),
		rust_futex_pi_owner_test_count(
			RUST_FUTEX_PI_OWNER_STAGE_EXIT_RACE),
		rust_futex_pi_owner_test_count(
			RUST_FUTEX_PI_OWNER_STAGE_ATTACH_OWNER));
#else
	KUNIT_ASSERT_TRUE_MSG(test, futex_pi_owner_test_wait_waiters(address),
			      "waiter ret=%d", waiter.ret);
#endif
	{
		u32 user_value;

		KUNIT_ASSERT_EQ(test, 0,
				get_user(user_value, (u32 __user *)address));
		KUNIT_EXPECT_NE(test, 0, user_value & FUTEX_WAITERS);
	}
	complete(&runner.owner.release);
	KUNIT_ASSERT_TRUE(
		test, wait_for_completion_timeout(&waiter.done,
						  FUTEX_PI_OWNER_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 0, waiter.ret);
	KUNIT_EXPECT_EQ(test, 0, waiter.unlock_ret);
	KUNIT_EXPECT_TRUE(
		test, wait_for_completion_timeout(&runner.owner.done,
						  FUTEX_PI_OWNER_TEST_TIMEOUT));
	KUNIT_EXPECT_TRUE(
		test, wait_for_completion_timeout(&runner.done,
						  FUTEX_PI_OWNER_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 0, runner.owner.unlock_ret);
	KUNIT_EXPECT_GT(test, runner.wait_retval, 0);
	futex_pi_owner_test_stop_waiters(test, &waiter_task, 1);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(owner_task));
}

static void futex_pi_owner_test_existing_state(struct kunit *test)
{
	struct futex_pi_owner_test_owner_runner runner;
	struct futex_pi_owner_test_waiter waiters[2];
	struct task_struct *owner_task;
	struct task_struct *waiter_tasks[2];
	unsigned int index;
	unsigned long address;

	address = futex_pi_owner_test_map(test, 0);
	owner_task = futex_pi_owner_test_start_owner(test, &runner, address);
	futex_pi_owner_test_wait_owner_started(test, &runner);
#ifdef CONFIG_RUST_FUTEX_PI_OWNER
	rust_futex_pi_owner_test_reset();
#endif
	for (index = 0; index < ARRAY_SIZE(waiters); index++)
		waiter_tasks[index] = futex_pi_owner_test_start_waiter(
			test, &waiters[index], address);
#ifdef CONFIG_RUST_FUTEX_PI_OWNER
	{
		unsigned long deadline = jiffies + FUTEX_PI_OWNER_TEST_TIMEOUT;

		do {
			if (rust_futex_pi_owner_test_count(
				    RUST_FUTEX_PI_OWNER_STAGE_EXISTING_STATE))
				break;
			msleep(FUTEX_PI_OWNER_TEST_POLL_MS);
		} while (time_before(jiffies, deadline));
	}
	KUNIT_ASSERT_GT(test,
			rust_futex_pi_owner_test_count(
				RUST_FUTEX_PI_OWNER_STAGE_EXISTING_STATE),
			0);
#else
	msleep(FUTEX_PI_OWNER_TEST_POLL_MS);
#endif
	KUNIT_ASSERT_TRUE(test, futex_pi_owner_test_wait_waiters(address));
	complete(&runner.owner.release);
	for (index = 0; index < ARRAY_SIZE(waiters); index++) {
		KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
						&waiters[index].done,
						FUTEX_PI_OWNER_TEST_TIMEOUT));
		KUNIT_EXPECT_EQ(test, 0, waiters[index].ret);
		KUNIT_EXPECT_EQ(test, 0, waiters[index].unlock_ret);
	}
	KUNIT_EXPECT_TRUE(
		test, wait_for_completion_timeout(&runner.owner.done,
						  FUTEX_PI_OWNER_TEST_TIMEOUT));
	KUNIT_EXPECT_TRUE(
		test, wait_for_completion_timeout(&runner.done,
						  FUTEX_PI_OWNER_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 0, runner.owner.unlock_ret);
	KUNIT_EXPECT_GT(test, runner.wait_retval, 0);
	futex_pi_owner_test_stop_waiters(test, waiter_tasks,
					 ARRAY_SIZE(waiter_tasks));
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(owner_task));
}

static void futex_pi_owner_test_repeat(struct kunit *test)
{
	unsigned int iteration;
	unsigned long address;

	address = futex_pi_owner_test_map(test, 0);
	for (iteration = 0; iteration < FUTEX_PI_OWNER_TEST_REPEATS;
	     iteration++) {
		KUNIT_ASSERT_EQ(test, 0,
				do_futex((u32 __user *)address,
					 FUTEX_LOCK_PI | FUTEX_PRIVATE_FLAG, 0,
					 NULL, NULL, 0, 0));
		KUNIT_ASSERT_EQ(test, 0,
				do_futex((u32 __user *)address,
					 FUTEX_UNLOCK_PI | FUTEX_PRIVATE_FLAG,
					 0, NULL, NULL, 0, 0));
	}
}

#ifdef CONFIG_RUST_FUTEX_PI_OWNER
static void futex_pi_owner_test_decisions(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_PI_OWNER_INVALID,
			rust_futex_pi_owner_test_attach_action(0, false, 0));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_PI_OWNER_ATTACH,
			rust_futex_pi_owner_test_attach_action(FUTEX_OWNER_DIED,
							       false, 0));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_PI_OWNER_INVALID,
			rust_futex_pi_owner_test_attach_action(
				FUTEX_OWNER_DIED | 7, false, 0));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_PI_OWNER_ATTACH,
			rust_futex_pi_owner_test_attach_action(7, true, 7));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_PI_OWNER_INVALID,
			rust_futex_pi_owner_test_attach_action(8, true, 7));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_PI_OWNER_ATTACH,
			rust_futex_pi_owner_test_attach_action(
				FUTEX_OWNER_DIED | FUTEX_WAITERS, true, 7));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_PI_OWNER_INVALID,
			rust_futex_pi_owner_test_attach_action(FUTEX_WAITERS,
							       false, 0));

	KUNIT_EXPECT_EQ(test, RUST_FUTEX_PI_OWNER_STATE_CONTINUE,
			rust_futex_pi_owner_test_state_action(FUTEX_STATE_OK));
	KUNIT_EXPECT_EQ(
		test, RUST_FUTEX_PI_OWNER_STATE_EXITING,
		rust_futex_pi_owner_test_state_action(FUTEX_STATE_EXITING));
	KUNIT_EXPECT_EQ(
		test, RUST_FUTEX_PI_OWNER_STATE_EXIT_RACE,
		rust_futex_pi_owner_test_state_action(FUTEX_STATE_DEAD));

	KUNIT_EXPECT_EQ(test, RUST_FUTEX_PI_OWNER_ATTACH,
			rust_futex_pi_owner_test_update_action(0, 7, 7));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_PI_OWNER_INVALID,
			rust_futex_pi_owner_test_update_action(-EFAULT, 7, 7));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_PI_OWNER_INVALID,
			rust_futex_pi_owner_test_update_action(0, 8, 7));
}

static void futex_pi_owner_test_failure_injection(struct kunit *test)
{
	unsigned long address;

	address = futex_pi_owner_test_map(test, 0);
	rust_futex_pi_owner_test_reset();
	rust_futex_pi_owner_test_fail_next(RUST_FUTEX_PI_OWNER_STAGE_TAKEOVER);
	KUNIT_ASSERT_EQ(test, 0,
			do_futex((u32 __user *)address,
				 FUTEX_LOCK_PI | FUTEX_PRIVATE_FLAG, 0, NULL,
				 NULL, 0, 0));
	KUNIT_ASSERT_EQ(test, 0,
			do_futex((u32 __user *)address,
				 FUTEX_UNLOCK_PI | FUTEX_PRIVATE_FLAG, 0, NULL,
				 NULL, 0, 0));
	KUNIT_EXPECT_EQ(test, 1, rust_futex_pi_owner_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_futex_pi_owner_test_count(
				RUST_FUTEX_PI_OWNER_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1,
			rust_futex_pi_owner_test_count(
				RUST_FUTEX_PI_OWNER_STAGE_TAKEOVER));
	KUNIT_EXPECT_EQ(test, 1,
			rust_futex_pi_owner_test_count(
				RUST_FUTEX_PI_OWNER_STAGE_COMPLETE));
}
#endif

#ifdef CONFIG_RUST_FUTEX_PI_STATE
static void futex_pi_state_test_failure_injection(struct kunit *test)
{
	unsigned long address;
	unsigned int count;
	unsigned int stage;

	address = futex_pi_owner_test_map(test, 0);
	rust_futex_pi_state_test_reset();
	rust_futex_pi_state_test_fail_next(RUST_FUTEX_PI_STATE_LOCK_VALIDATE);
	KUNIT_EXPECT_EQ(test, -EAGAIN,
			futex_lock_pi((u32 __user *)address, FUTEX_PRIVATE_FLAG,
				      NULL, 0));
	KUNIT_EXPECT_EQ(test, 1, rust_futex_pi_state_test_failure_count());
	count = rust_futex_pi_state_test_count(RUST_FUTEX_PI_STATE_LOCK_ENTRY);
	KUNIT_EXPECT_EQ(test, 1, count);
	stage = RUST_FUTEX_PI_STATE_LOCK_VALIDATE;
	count = rust_futex_pi_state_test_count(stage);
	KUNIT_EXPECT_EQ(test, 1, count);
	count = rust_futex_pi_state_test_count(RUST_FUTEX_PI_STATE_STAGE_COUNT);
	KUNIT_EXPECT_EQ(test, 0, count);
}

static void futex_pi_state_test_handoff_action(struct kunit *test)
{
	unsigned int action;

	action = rust_futex_pi_state_test_handoff_action(FUTEX_WAITERS | 7,
							 FUTEX_WAITERS | 7);
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_PI_STATE_HANDOFF_OK, action);
	action = rust_futex_pi_state_test_handoff_action(FUTEX_WAITERS | 7, 7);
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_PI_STATE_HANDOFF_RETRY, action);
	action = rust_futex_pi_state_test_handoff_action(FUTEX_OWNER_DIED | 8,
							 7);
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_PI_STATE_HANDOFF_INVALID, action);
}
#endif

static struct kunit_case futex_pi_owner_test_cases[] = {
	KUNIT_CASE(futex_pi_owner_test_lock_unlock),
	KUNIT_CASE(futex_pi_owner_test_deadlock),
	KUNIT_CASE(futex_pi_owner_test_missing_owner),
	KUNIT_CASE(futex_pi_owner_test_kthread_owner),
	KUNIT_CASE(futex_pi_owner_test_trylock_contended),
	KUNIT_CASE(futex_pi_owner_test_first_waiter),
	KUNIT_CASE(futex_pi_owner_test_existing_state),
	KUNIT_CASE(futex_pi_owner_test_repeat),
#ifdef CONFIG_RUST_FUTEX_PI_OWNER
	KUNIT_CASE(futex_pi_owner_test_decisions),
	KUNIT_CASE(futex_pi_owner_test_failure_injection),
#endif
#ifdef CONFIG_RUST_FUTEX_PI_STATE
	KUNIT_CASE(futex_pi_state_test_failure_injection),
	KUNIT_CASE(futex_pi_state_test_handoff_action),
#endif
	{}
};

static struct kunit_suite futex_pi_owner_test_suite = {
	.name = "futex_pi_owner",
	.test_cases = futex_pi_owner_test_cases,
};

kunit_test_suite(futex_pi_owner_test_suite);

MODULE_DESCRIPTION("KUnit tests for futex PI owner state machines");
MODULE_LICENSE("GPL");
