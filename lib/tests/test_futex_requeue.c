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

#define FUTEX_REQUEUE_TEST_WAITERS 4
#define FUTEX_REQUEUE_TEST_REPEATS 8
#define FUTEX_REQUEUE_TEST_TIMEOUT (2 * HZ)
#define FUTEX_REQUEUE_TEST_POLL_MS 5
#define FUTEX_REQUEUE_TEST_PI_TIMEOUT_NS (2 * NSEC_PER_SEC)

struct futex_requeue_test_waiter {
	struct completion started;
	struct completion done;
	struct mm_struct *mm;
	u32 __user *uaddr;
	u32 expected;
	int ret;
};

#ifdef CONFIG_FUTEX_PI
struct futex_requeue_test_pi_waiter {
	struct completion started;
	struct completion done;
	struct mm_struct *mm;
	u32 __user *uaddr;
	u32 __user *uaddr2;
	ktime_t timeout;
	u32 expected;
	int ret;
	int unlock_ret;
};

struct futex_requeue_test_pi_owner {
	struct completion started;
	struct completion release;
	struct completion done;
	struct mm_struct *mm;
	u32 __user *uaddr;
	int lock_ret;
	int unlock_ret;
};

struct futex_requeue_test_pi_owner_runner {
	struct completion done;
	struct futex_requeue_test_pi_owner owner;
	int wait_retval;
	int status;
};
#endif

static unsigned long futex_requeue_test_map(struct kunit *test, u32 value)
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

static int futex_requeue_test_waiter_fn(void *data)
{
	struct futex_requeue_test_waiter *waiter = data;

	kthread_use_mm(waiter->mm);
	complete(&waiter->started);
	waiter->ret = futex_wait(waiter->uaddr, 0, waiter->expected, NULL,
				 FUTEX_BITSET_MATCH_ANY);
	complete(&waiter->done);
	kthread_unuse_mm(waiter->mm);

	while (!kthread_should_stop())
		schedule();

	return 0;
}

#ifdef CONFIG_FUTEX_PI
static int futex_requeue_test_pi_waiter_fn(void *data)
{
	struct futex_requeue_test_pi_waiter *waiter = data;

	kthread_use_mm(waiter->mm);
	complete(&waiter->started);
	waiter->ret = do_futex(waiter->uaddr,
			       FUTEX_WAIT_REQUEUE_PI | FUTEX_PRIVATE_FLAG,
			       waiter->expected, &waiter->timeout,
			       waiter->uaddr2, 0, 0);
	if (!waiter->ret)
		waiter->unlock_ret = do_futex(
			waiter->uaddr2, FUTEX_UNLOCK_PI | FUTEX_PRIVATE_FLAG, 0,
			NULL, NULL, 0, 0);
	complete(&waiter->done);

	/* Release PI state while the private futex address space is attached. */
	futex_exit_exec_release(current);
	futex_exec_done(current);
	kthread_unuse_mm(waiter->mm);

	while (!kthread_should_stop())
		schedule();

	return 0;
}

static int futex_requeue_test_pi_owner_fn(void *data)
{
	struct futex_requeue_test_pi_owner *owner = data;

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

static int futex_requeue_test_pi_owner_runner_fn(void *data)
{
	struct futex_requeue_test_pi_owner_runner *runner = data;
	pid_t pid;

	kthread_use_mm(runner->owner.mm);
	kernel_sigaction(SIGCHLD, SIG_DFL);
	pid = user_mode_thread(futex_requeue_test_pi_owner_fn, &runner->owner,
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
#endif

static struct task_struct *
futex_requeue_test_start_waiter(struct kunit *test,
				struct futex_requeue_test_waiter *waiter,
				unsigned long address, u32 expected)
{
	struct task_struct *task;

	memset(waiter, 0, sizeof(*waiter));
	init_completion(&waiter->started);
	init_completion(&waiter->done);
	waiter->mm = current->mm;
	waiter->uaddr = (u32 __user *)address;
	waiter->expected = expected;
	task = kthread_run(futex_requeue_test_waiter_fn, waiter,
			   "futex-requeue-waiter");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);

	return task;
}

#ifdef CONFIG_FUTEX_PI
static void futex_requeue_test_stop_waiters(struct kunit *test,
					    struct task_struct **tasks,
					    unsigned int count);

static struct task_struct *futex_requeue_test_start_pi_waiter(
	struct kunit *test, struct futex_requeue_test_pi_waiter *waiter,
	unsigned long source, unsigned long target, u32 expected)
{
	struct task_struct *task;

	memset(waiter, 0, sizeof(*waiter));
	init_completion(&waiter->started);
	init_completion(&waiter->done);
	waiter->mm = current->mm;
	waiter->uaddr = (u32 __user *)source;
	waiter->uaddr2 = (u32 __user *)target;
	waiter->expected = expected;
	waiter->timeout = ktime_get() + FUTEX_REQUEUE_TEST_PI_TIMEOUT_NS;
	task = kthread_run(futex_requeue_test_pi_waiter_fn, waiter,
			   "futex-requeue-pi-waiter");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);

	return task;
}

static struct task_struct *futex_requeue_test_start_pi_owner(
	struct kunit *test, struct futex_requeue_test_pi_owner_runner *runner,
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
	task = kthread_run(futex_requeue_test_pi_owner_runner_fn, runner,
			   "futex-requeue-pi-owner");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);

	return task;
}

static void futex_requeue_test_wait_pi_owner(
	struct kunit *test, struct task_struct *task,
	struct futex_requeue_test_pi_owner_runner *runner)
{
	KUNIT_EXPECT_TRUE(
		test, wait_for_completion_timeout(&runner->owner.done,
						  FUTEX_REQUEUE_TEST_TIMEOUT));
	KUNIT_EXPECT_TRUE(
		test, wait_for_completion_timeout(&runner->done,
						  FUTEX_REQUEUE_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 0, runner->owner.lock_ret);
	KUNIT_EXPECT_EQ(test, 0, runner->owner.unlock_ret);
	KUNIT_EXPECT_GT(test, runner->wait_retval, 0);
	futex_requeue_test_stop_waiters(test, &task, 1);
}
#endif

static void futex_requeue_test_stop_waiters(struct kunit *test,
					    struct task_struct **tasks,
					    unsigned int count)
{
	unsigned int index;

	for (index = 0; index < count; index++)
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[index]));
}

static bool futex_requeue_test_wait_for_count(unsigned long address,
					      unsigned int expected)
{
	unsigned long deadline = jiffies + FUTEX_REQUEUE_TEST_TIMEOUT;

	do {
		if (futex_requeue_test_waiter_count((u32 __user *)address, 0) ==
		    expected)
			return true;
		msleep(FUTEX_REQUEUE_TEST_POLL_MS);
	} while (time_before(jiffies, deadline));

	return false;
}

static bool
futex_requeue_test_all_done(struct futex_requeue_test_waiter *waiters,
			    unsigned int count)
{
	unsigned int index;

	for (index = 0; index < count; index++) {
		if (!completion_done(&waiters[index].done))
			return false;
	}

	return true;
}

static bool
futex_requeue_test_wake_all(unsigned long address1, unsigned long address2,
			    struct futex_requeue_test_waiter *waiters,
			    unsigned int count)
{
	unsigned long deadline = jiffies + FUTEX_REQUEUE_TEST_TIMEOUT;

	do {
		futex_wake((u32 __user *)address1, 0, NULL, count,
			   FUTEX_BITSET_MATCH_ANY);
		futex_wake((u32 __user *)address2, 0, NULL, count,
			   FUTEX_BITSET_MATCH_ANY);
		if (futex_requeue_test_all_done(waiters, count))
			return true;
		msleep(FUTEX_REQUEUE_TEST_POLL_MS);
	} while (time_before(jiffies, deadline));

	return false;
}

static void futex_requeue_test_validation(struct kunit *test)
{
	unsigned long source;
	unsigned long target;
	u32 __user *source_uaddr;
	u32 __user *target_uaddr;

	source = futex_requeue_test_map(test, 1);
	target = futex_requeue_test_map(test, 1);
	source_uaddr = (u32 __user *)source;
	target_uaddr = (u32 __user *)target;

	KUNIT_EXPECT_EQ(test, -EINVAL,
			futex_requeue(source_uaddr, 0, target_uaddr, 0, -1, 1,
				      NULL, 0));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			futex_requeue(source_uaddr, 0, target_uaddr, 0, 1, -1,
				      NULL, 0));
	KUNIT_EXPECT_EQ(test, 0,
			futex_requeue(source_uaddr, 0, target_uaddr, 0, 0, 0,
				      NULL, 0));
#ifdef CONFIG_FUTEX_PI
	KUNIT_EXPECT_EQ(test, -EINVAL,
			futex_requeue(source_uaddr, 0, source_uaddr, 0, 1, 0,
				      NULL, 1));
#endif
}

static void futex_requeue_test_compare_value(struct kunit *test)
{
	unsigned long source;
	unsigned long target;
	u32 expected = 2;

	source = futex_requeue_test_map(test, 1);
	target = futex_requeue_test_map(test, 1);
	KUNIT_EXPECT_EQ(test, -EAGAIN,
			futex_requeue((u32 __user *)source, 0,
				      (u32 __user *)target, 0, 0, 1, &expected,
				      0));

	expected = 1;
	KUNIT_EXPECT_EQ(test, 0,
			futex_requeue((u32 __user *)source, 0,
				      (u32 __user *)target, 0, 0, 1, &expected,
				      0));
}

static void futex_requeue_test_move_all(struct kunit *test)
{
	struct futex_requeue_test_waiter waiters[FUTEX_REQUEUE_TEST_WAITERS];
	struct task_struct *tasks[FUTEX_REQUEUE_TEST_WAITERS];
	unsigned long source;
	unsigned long target;
	unsigned int index;
	int ret;

	source = futex_requeue_test_map(test, 1);
	target = futex_requeue_test_map(test, 1);
	for (index = 0; index < ARRAY_SIZE(waiters); index++) {
		tasks[index] = futex_requeue_test_start_waiter(
			test, &waiters[index], source, 1);
	}
	for (index = 0; index < ARRAY_SIZE(waiters); index++) {
		KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
						&waiters[index].started,
						FUTEX_REQUEUE_TEST_TIMEOUT));
	}
	KUNIT_ASSERT_TRUE(test, futex_requeue_test_wait_for_count(
					source, ARRAY_SIZE(waiters)));

	ret = futex_requeue((u32 __user *)source, 0, (u32 __user *)target, 0, 0,
			    ARRAY_SIZE(waiters), NULL, 0);
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(waiters), ret);
	KUNIT_EXPECT_EQ(test, 0,
			futex_requeue_test_waiter_count((u32 __user *)source,
							0));
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(waiters),
			futex_requeue_test_waiter_count((u32 __user *)target,
							0));
	KUNIT_ASSERT_TRUE(test,
			  futex_requeue_test_wake_all(source, target, waiters,
						      ARRAY_SIZE(waiters)));
	for (index = 0; index < ARRAY_SIZE(waiters); index++)
		KUNIT_EXPECT_EQ(test, 0, waiters[index].ret);
	futex_requeue_test_stop_waiters(test, tasks, ARRAY_SIZE(tasks));
}

static void futex_requeue_test_wake_and_move(struct kunit *test)
{
	struct futex_requeue_test_waiter waiters[FUTEX_REQUEUE_TEST_WAITERS];
	struct task_struct *tasks[FUTEX_REQUEUE_TEST_WAITERS];
	unsigned long source;
	unsigned long target;
	unsigned int index;
	int ret;

	source = futex_requeue_test_map(test, 1);
	target = futex_requeue_test_map(test, 1);
	for (index = 0; index < ARRAY_SIZE(waiters); index++) {
		tasks[index] = futex_requeue_test_start_waiter(
			test, &waiters[index], source, 1);
	}
	for (index = 0; index < ARRAY_SIZE(waiters); index++) {
		KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
						&waiters[index].started,
						FUTEX_REQUEUE_TEST_TIMEOUT));
	}
	KUNIT_ASSERT_TRUE(test, futex_requeue_test_wait_for_count(
					source, ARRAY_SIZE(waiters)));

	ret = futex_requeue((u32 __user *)source, 0, (u32 __user *)target, 0, 1,
			    2, NULL, 0);
	KUNIT_EXPECT_EQ(test, 3, ret);
	KUNIT_EXPECT_EQ(test, 1,
			futex_requeue_test_waiter_count((u32 __user *)source,
							0));
	KUNIT_EXPECT_EQ(test, 2,
			futex_requeue_test_waiter_count((u32 __user *)target,
							0));
	KUNIT_ASSERT_TRUE(test,
			  futex_requeue_test_wake_all(source, target, waiters,
						      ARRAY_SIZE(waiters)));
	for (index = 0; index < ARRAY_SIZE(waiters); index++)
		KUNIT_EXPECT_EQ(test, 0, waiters[index].ret);
	futex_requeue_test_stop_waiters(test, tasks, ARRAY_SIZE(tasks));
}

static void futex_requeue_test_zero_budget(struct kunit *test)
{
	struct futex_requeue_test_waiter waiter;
	struct task_struct *task;
	unsigned long source;
	unsigned long target;

	source = futex_requeue_test_map(test, 1);
	target = futex_requeue_test_map(test, 1);
	task = futex_requeue_test_start_waiter(test, &waiter, source, 1);
	KUNIT_ASSERT_TRUE(
		test, wait_for_completion_timeout(&waiter.started,
						  FUTEX_REQUEUE_TEST_TIMEOUT));
	KUNIT_ASSERT_TRUE(test, futex_requeue_test_wait_for_count(source, 1));

	KUNIT_EXPECT_EQ(test, 0,
			futex_requeue((u32 __user *)source, 0,
				      (u32 __user *)target, 0, 0, 0, NULL, 0));
	KUNIT_EXPECT_EQ(test, 1,
			futex_requeue_test_waiter_count((u32 __user *)source,
							0));
	KUNIT_EXPECT_EQ(test, 0,
			futex_requeue_test_waiter_count((u32 __user *)target,
							0));
	KUNIT_ASSERT_TRUE(test, futex_requeue_test_wake_all(source, target,
							    &waiter, 1));
	KUNIT_EXPECT_EQ(test, 0, waiter.ret);
	futex_requeue_test_stop_waiters(test, &task, 1);
}

static void futex_requeue_test_repeat(struct kunit *test)
{
	unsigned long source;
	unsigned long target;
	unsigned int iteration;

	source = futex_requeue_test_map(test, 1);
	target = futex_requeue_test_map(test, 1);
	for (iteration = 0; iteration < FUTEX_REQUEUE_TEST_REPEATS;
	     iteration++) {
		struct futex_requeue_test_waiter waiter;
		struct task_struct *task;

		task = futex_requeue_test_start_waiter(test, &waiter, source,
						       1);
		KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
						&waiter.started,
						FUTEX_REQUEUE_TEST_TIMEOUT));
		KUNIT_ASSERT_TRUE(test,
				  futex_requeue_test_wait_for_count(source, 1));
		KUNIT_EXPECT_EQ(test, 1,
				futex_requeue((u32 __user *)source, 0,
					      (u32 __user *)target, 0, 0, 1,
					      NULL, 0));
		KUNIT_ASSERT_TRUE(test, futex_requeue_test_wake_all(
						source, target, &waiter, 1));
		KUNIT_EXPECT_EQ(test, 0, waiter.ret);
		futex_requeue_test_stop_waiters(test, &task, 1);
	}
}

#ifdef CONFIG_FUTEX_PI
static void futex_requeue_test_pi_uncontended(struct kunit *test)
{
	struct futex_requeue_test_pi_waiter waiter;
	struct task_struct *task;
	unsigned long source;
	unsigned long target;

	source = futex_requeue_test_map(test, 0);
	target = futex_requeue_test_map(test, 0);
	task = futex_requeue_test_start_pi_waiter(test, &waiter, source, target,
						  0);
	KUNIT_EXPECT_TRUE(
		test, wait_for_completion_timeout(&waiter.started,
						  FUTEX_REQUEUE_TEST_TIMEOUT));
	KUNIT_EXPECT_TRUE(test, futex_requeue_test_wait_for_count(source, 1));

	KUNIT_EXPECT_EQ(test, 1,
			futex_requeue((u32 __user *)source, 0,
				      (u32 __user *)target, 0, 1, 0, NULL, 1));
	KUNIT_EXPECT_EQ(test, 0,
			futex_requeue_test_waiter_count((u32 __user *)source,
							0));
	KUNIT_EXPECT_EQ(test, 0,
			futex_requeue_test_waiter_count((u32 __user *)target,
							0));
	KUNIT_EXPECT_TRUE(
		test, wait_for_completion_timeout(&waiter.done,
						  FUTEX_REQUEUE_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 0, waiter.ret);
	KUNIT_EXPECT_EQ(test, 0, waiter.unlock_ret);
	futex_requeue_test_stop_waiters(test, &task, 1);
}

static void futex_requeue_test_pi_contended(struct kunit *test)
{
	struct futex_requeue_test_pi_waiter waiter;
	struct futex_requeue_test_pi_owner_runner owner_runner;
	struct task_struct *owner_task;
	struct task_struct *task;
	unsigned long source;
	unsigned long target;

	source = futex_requeue_test_map(test, 0);
	target = futex_requeue_test_map(test, 0);
	owner_task =
		futex_requeue_test_start_pi_owner(test, &owner_runner, target);
	KUNIT_ASSERT_TRUE(
		test, wait_for_completion_timeout(&owner_runner.owner.started,
						  FUTEX_REQUEUE_TEST_TIMEOUT));
	KUNIT_ASSERT_EQ(test, 0, owner_runner.owner.lock_ret);
	task = futex_requeue_test_start_pi_waiter(test, &waiter, source, target,
						  0);
	KUNIT_EXPECT_TRUE(
		test, wait_for_completion_timeout(&waiter.started,
						  FUTEX_REQUEUE_TEST_TIMEOUT));
	KUNIT_EXPECT_TRUE(test, futex_requeue_test_wait_for_count(source, 1));

	KUNIT_EXPECT_EQ(test, 1,
			do_futex((u32 __user *)source,
				 FUTEX_CMP_REQUEUE_PI | FUTEX_PRIVATE_FLAG, 1,
				 NULL, (u32 __user *)target, 0, 0));
	KUNIT_EXPECT_EQ(test, 0,
			futex_requeue_test_waiter_count((u32 __user *)source,
							0));
	KUNIT_EXPECT_EQ(test, 1,
			futex_requeue_test_waiter_count((u32 __user *)target,
							0));
	complete(&owner_runner.owner.release);
	KUNIT_EXPECT_TRUE(
		test, wait_for_completion_timeout(&waiter.done,
						  FUTEX_REQUEUE_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 0, waiter.ret);
	KUNIT_EXPECT_EQ(test, 0, waiter.unlock_ret);
	futex_requeue_test_stop_waiters(test, &task, 1);
	futex_requeue_test_wait_pi_owner(test, owner_task, &owner_runner);
}

static void futex_requeue_test_pi_target_mismatch(struct kunit *test)
{
	struct futex_requeue_test_pi_waiter waiter;
	struct task_struct *task;
	unsigned long source;
	unsigned long target;
	unsigned long wrong_target;

	source = futex_requeue_test_map(test, 0);
	target = futex_requeue_test_map(test, 0);
	wrong_target = futex_requeue_test_map(test, 0);
	task = futex_requeue_test_start_pi_waiter(test, &waiter, source, target,
						  0);
	KUNIT_EXPECT_TRUE(
		test, wait_for_completion_timeout(&waiter.started,
						  FUTEX_REQUEUE_TEST_TIMEOUT));
	KUNIT_EXPECT_TRUE(test, futex_requeue_test_wait_for_count(source, 1));

	KUNIT_EXPECT_EQ(test, -EINVAL,
			futex_requeue((u32 __user *)source, 0,
				      (u32 __user *)wrong_target, 0, 1, 0, NULL,
				      1));
	KUNIT_EXPECT_EQ(test, 1,
			futex_requeue_test_waiter_count((u32 __user *)source,
							0));

	KUNIT_EXPECT_EQ(test, 1,
			futex_requeue((u32 __user *)source, 0,
				      (u32 __user *)target, 0, 1, 0, NULL, 1));
	KUNIT_EXPECT_TRUE(
		test, wait_for_completion_timeout(&waiter.done,
						  FUTEX_REQUEUE_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 0, waiter.ret);
	KUNIT_EXPECT_EQ(test, 0, waiter.unlock_ret);
	futex_requeue_test_stop_waiters(test, &task, 1);
}

static void futex_requeue_test_pi_plain_mismatch(struct kunit *test)
{
	struct futex_requeue_test_waiter waiter;
	struct task_struct *task;
	unsigned long source;
	unsigned long target;

	source = futex_requeue_test_map(test, 1);
	target = futex_requeue_test_map(test, 0);
	task = futex_requeue_test_start_waiter(test, &waiter, source, 1);
	KUNIT_EXPECT_TRUE(
		test, wait_for_completion_timeout(&waiter.started,
						  FUTEX_REQUEUE_TEST_TIMEOUT));
	KUNIT_EXPECT_TRUE(test, futex_requeue_test_wait_for_count(source, 1));

	KUNIT_EXPECT_EQ(test, -EINVAL,
			futex_requeue((u32 __user *)source, 0,
				      (u32 __user *)target, 0, 1, 0, NULL, 1));
	KUNIT_EXPECT_EQ(test, 1,
			futex_requeue_test_waiter_count((u32 __user *)source,
							0));
	KUNIT_ASSERT_TRUE(test, futex_requeue_test_wake_all(source, target,
							    &waiter, 1));
	KUNIT_EXPECT_EQ(test, 0, waiter.ret);
	futex_requeue_test_stop_waiters(test, &task, 1);
}

static void futex_requeue_test_pi_repeat(struct kunit *test)
{
	unsigned long source;
	unsigned long target;
	unsigned int iteration;

	source = futex_requeue_test_map(test, 0);
	target = futex_requeue_test_map(test, 0);
	for (iteration = 0; iteration < FUTEX_REQUEUE_TEST_REPEATS;
	     iteration++) {
		struct futex_requeue_test_pi_waiter waiter;
		struct task_struct *task;

		task = futex_requeue_test_start_pi_waiter(test, &waiter, source,
							  target, 0);
		KUNIT_EXPECT_TRUE(test, wait_for_completion_timeout(
						&waiter.started,
						FUTEX_REQUEUE_TEST_TIMEOUT));
		KUNIT_EXPECT_TRUE(test,
				  futex_requeue_test_wait_for_count(source, 1));
		KUNIT_EXPECT_EQ(test, 1,
				futex_requeue((u32 __user *)source, 0,
					      (u32 __user *)target, 0, 1, 0,
					      NULL, 1));
		KUNIT_EXPECT_TRUE(test, wait_for_completion_timeout(
						&waiter.done,
						FUTEX_REQUEUE_TEST_TIMEOUT));
		KUNIT_EXPECT_EQ(test, 0, waiter.ret);
		KUNIT_EXPECT_EQ(test, 0, waiter.unlock_ret);
		futex_requeue_test_stop_waiters(test, &task, 1);
	}
}
#endif

#ifdef CONFIG_RUST_FUTEX_REQUEUE
static void futex_requeue_test_decisions(struct kunit *test)
{
	unsigned int count;

	count = rust_futex_requeue_test_count(RUST_FUTEX_REQUEUE_STAGE_COUNT);
	KUNIT_EXPECT_EQ(test, 0, count);
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_REQUEUE_WAKE,
			rust_futex_requeue_test_action(1, 1));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_REQUEUE_MOVE,
			rust_futex_requeue_test_action(2, 1));
	KUNIT_EXPECT_TRUE(test, rust_futex_requeue_test_limit(0, 0, 0));
	KUNIT_EXPECT_FALSE(test, rust_futex_requeue_test_limit(0, 0, 1));
	KUNIT_EXPECT_FALSE(test, rust_futex_requeue_test_limit(1, 1, 1));
	KUNIT_EXPECT_TRUE(test, rust_futex_requeue_test_limit(2, 1, 1));
	KUNIT_EXPECT_TRUE(test, rust_futex_requeue_test_limit(3, 1, 2));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_REQUEUE_PROXY_CONTINUE,
			rust_futex_requeue_test_proxy_step(0));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_REQUEUE_PROXY_WOKEN,
			rust_futex_requeue_test_proxy_step(1));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_REQUEUE_PROXY_FAULT,
			rust_futex_requeue_test_proxy_step(-EFAULT));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_REQUEUE_PROXY_RETRY,
			rust_futex_requeue_test_proxy_step(-EBUSY));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_REQUEUE_PROXY_RETRY,
			rust_futex_requeue_test_proxy_step(-EAGAIN));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_REQUEUE_PROXY_STOP,
			rust_futex_requeue_test_proxy_step(-EINVAL));
}

static void futex_requeue_test_failure_injection(struct kunit *test)
{
	unsigned long source;
	unsigned long target;

	source = futex_requeue_test_map(test, 1);
	target = futex_requeue_test_map(test, 1);
	rust_futex_requeue_test_reset();
	rust_futex_requeue_test_fail_next(RUST_FUTEX_REQUEUE_STAGE_KEY1);
	KUNIT_EXPECT_EQ(test, 0,
			futex_requeue((u32 __user *)source, 0,
				      (u32 __user *)target, 0, 0, 0, NULL, 0));
	KUNIT_EXPECT_EQ(test, 1, rust_futex_requeue_test_failure_count());
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_futex_requeue_test_count(RUST_FUTEX_REQUEUE_STAGE_KEY1));

	rust_futex_requeue_test_reset();
	rust_futex_requeue_test_fail_next(RUST_FUTEX_REQUEUE_STAGE_FLUSH);
	KUNIT_EXPECT_EQ(test, 0,
			futex_requeue((u32 __user *)source, 0,
				      (u32 __user *)target, 0, 0, 0, NULL, 0));
	KUNIT_EXPECT_EQ(test, 1, rust_futex_requeue_test_failure_count());
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_futex_requeue_test_count(RUST_FUTEX_REQUEUE_STAGE_FLUSH));
}

static void futex_requeue_test_wait_failure(struct kunit *test)
{
	const unsigned int stage = RUST_FUTEX_REQUEUE_STAGE_WAIT_VALIDATE;
	unsigned long source;
	unsigned long target;
	unsigned int count;

	source = futex_requeue_test_map(test, 1);
	target = futex_requeue_test_map(test, 1);
	rust_futex_requeue_test_reset();
	rust_futex_requeue_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			futex_wait_requeue_pi((u32 __user *)source, 0, 1, NULL,
					      0, (u32 __user *)target));
	KUNIT_EXPECT_EQ(test, 1, rust_futex_requeue_test_failure_count());
	count = rust_futex_requeue_test_count(stage);
	KUNIT_EXPECT_EQ(test, 1, count);
}
#endif

static struct kunit_case futex_requeue_test_cases[] = {
	KUNIT_CASE(futex_requeue_test_validation),
	KUNIT_CASE(futex_requeue_test_compare_value),
	KUNIT_CASE(futex_requeue_test_move_all),
	KUNIT_CASE(futex_requeue_test_wake_and_move),
	KUNIT_CASE(futex_requeue_test_zero_budget),
	KUNIT_CASE(futex_requeue_test_repeat),
#ifdef CONFIG_FUTEX_PI
	KUNIT_CASE(futex_requeue_test_pi_uncontended),
	KUNIT_CASE(futex_requeue_test_pi_contended),
	KUNIT_CASE(futex_requeue_test_pi_target_mismatch),
	KUNIT_CASE(futex_requeue_test_pi_plain_mismatch),
	KUNIT_CASE(futex_requeue_test_pi_repeat),
#endif
#ifdef CONFIG_RUST_FUTEX_REQUEUE
	KUNIT_CASE(futex_requeue_test_decisions),
	KUNIT_CASE(futex_requeue_test_failure_injection),
	KUNIT_CASE(futex_requeue_test_wait_failure),
#endif
	{}
};

static struct kunit_suite futex_requeue_test_suite = {
	.name = "futex_requeue",
	.test_cases = futex_requeue_test_cases,
};

kunit_test_suite(futex_requeue_test_suite);

MODULE_DESCRIPTION("KUnit tests for futex requeue state machines");
MODULE_LICENSE("GPL");
