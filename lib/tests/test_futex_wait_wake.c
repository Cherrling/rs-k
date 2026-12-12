// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/futex-rust.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/sched/signal.h>
#include <linux/uaccess.h>
#include <uapi/linux/futex.h>

#define FUTEX_TEST_WAITERS 4
#define FUTEX_TEST_REPEATS 8
#define FUTEX_TEST_TIMEOUT (2 * HZ)
#define FUTEX_TEST_POLL_MS 5

struct futex_test_waiter {
	struct completion started;
	struct completion done;
	struct mm_struct *mm;
	u32 __user *uaddr;
	ktime_t timeout;
	u32 expected;
	u32 bitset;
	int ret;
	bool has_timeout;
};

static unsigned long futex_test_map(struct kunit *test, u32 value)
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

static int futex_test_waiter_fn(void *data)
{
	struct futex_test_waiter *waiter = data;
	ktime_t *timeout = NULL;

	kthread_use_mm(waiter->mm);
	allow_kernel_signal(SIGUSR1);
	complete(&waiter->started);
	if (waiter->has_timeout)
		timeout = &waiter->timeout;
	waiter->ret = futex_wait(waiter->uaddr, 0, waiter->expected, timeout,
				 waiter->bitset);
	flush_signals(current);
	disallow_signal(SIGUSR1);
	complete(&waiter->done);
	kthread_unuse_mm(waiter->mm);

	while (!kthread_should_stop())
		schedule();

	return 0;
}

static struct task_struct *
futex_test_start_waiter(struct kunit *test, struct futex_test_waiter *waiter,
			unsigned long address, u32 expected, u32 bitset,
			ktime_t timeout, bool has_timeout)
{
	struct task_struct *task;

	memset(waiter, 0, sizeof(*waiter));
	init_completion(&waiter->started);
	init_completion(&waiter->done);
	waiter->mm = current->mm;
	waiter->uaddr = (u32 __user *)address;
	waiter->expected = expected;
	waiter->bitset = bitset;
	waiter->timeout = timeout;
	waiter->has_timeout = has_timeout;
	task = kthread_run(futex_test_waiter_fn, waiter, "futex-test-waiter");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);

	return task;
}

static void futex_test_stop_waiters(struct kunit *test,
				    struct task_struct **tasks,
				    unsigned int count)
{
	unsigned int index;

	for (index = 0; index < count; index++)
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[index]));
}

static bool futex_test_all_done(struct futex_test_waiter *waiters,
				unsigned int count)
{
	unsigned int index;

	for (index = 0; index < count; index++) {
		if (!completion_done(&waiters[index].done))
			return false;
	}

	return true;
}

static int futex_test_wake_until_done(struct kunit *test, u32 __user *uaddr,
				      int nr_wake,
				      struct futex_test_waiter *waiters,
				      unsigned int count)
{
	unsigned long deadline = jiffies + FUTEX_TEST_TIMEOUT;
	int total = 0;

	do {
		int ret = futex_wake(uaddr, 0, NULL, nr_wake,
				     FUTEX_BITSET_MATCH_ANY);

		KUNIT_ASSERT_GE(test, ret, 0);
		KUNIT_ASSERT_LE(test, ret, nr_wake);
		total += ret;
		if (futex_test_all_done(waiters, count))
			return total;
		msleep(FUTEX_TEST_POLL_MS);
	} while (time_before(jiffies, deadline));

	return total;
}

static void futex_test_single_wake(struct kunit *test)
{
	struct futex_test_waiter waiter;
	struct task_struct *task;
	unsigned long address;
	u32 __user *uaddr;
	int woken;

	address = futex_test_map(test, 1);
	uaddr = (u32 __user *)address;
	task = futex_test_start_waiter(test, &waiter, address, 1,
				       FUTEX_BITSET_MATCH_ANY, 0, false);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&waiter.started, FUTEX_TEST_TIMEOUT));
	woken = futex_test_wake_until_done(test, uaddr, 1, &waiter, 1);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&waiter.done, FUTEX_TEST_TIMEOUT));
	KUNIT_EXPECT_GT(test, woken, 0);
	KUNIT_EXPECT_EQ(test, 0, waiter.ret);
	futex_test_stop_waiters(test, &task, 1);
}

static void futex_test_concurrent_limit(struct kunit *test)
{
	struct futex_test_waiter waiters[FUTEX_TEST_WAITERS];
	struct task_struct *tasks[FUTEX_TEST_WAITERS];
	unsigned long address;
	u32 __user *uaddr;
	unsigned int index;
	int woken;

	address = futex_test_map(test, 1);
	uaddr = (u32 __user *)address;
	for (index = 0; index < ARRAY_SIZE(waiters); index++) {
		tasks[index] = futex_test_start_waiter(test, &waiters[index],
						       address, 1,
						       FUTEX_BITSET_MATCH_ANY,
						       0, false);
	}
	for (index = 0; index < ARRAY_SIZE(waiters); index++) {
		KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
						&waiters[index].started,
						FUTEX_TEST_TIMEOUT));
	}

	woken = futex_test_wake_until_done(test, uaddr, 2, waiters,
					   ARRAY_SIZE(waiters));
	KUNIT_EXPECT_GT(test, woken, 0);
	for (index = 0; index < ARRAY_SIZE(waiters); index++) {
		KUNIT_ASSERT_TRUE(
			test, wait_for_completion_timeout(&waiters[index].done,
							  FUTEX_TEST_TIMEOUT));
		KUNIT_EXPECT_EQ(test, 0, waiters[index].ret);
	}
	futex_test_stop_waiters(test, tasks, ARRAY_SIZE(tasks));
}

static void futex_test_timeout(struct kunit *test)
{
	struct futex_test_waiter waiter;
	struct task_struct *task;
	unsigned long address;

	address = futex_test_map(test, 1);
	task = futex_test_start_waiter(test, &waiter, address, 1,
				       FUTEX_BITSET_MATCH_ANY,
				       ktime_get() + 20 * NSEC_PER_MSEC, true);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&waiter.started, FUTEX_TEST_TIMEOUT));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&waiter.done, FUTEX_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, -ETIMEDOUT, waiter.ret);
	futex_test_stop_waiters(test, &task, 1);
}

static void futex_test_signal(struct kunit *test)
{
	unsigned long address;
	unsigned int iteration;

	address = futex_test_map(test, 1);
	for (iteration = 0; iteration < 2; iteration++) {
		struct futex_test_waiter waiter;
		struct task_struct *task;
		ktime_t timeout = iteration ? ktime_get() + NSEC_PER_SEC : 0;
		int expected = iteration ? -ERESTART_RESTARTBLOCK :
					   -ERESTARTSYS;

		task = futex_test_start_waiter(test, &waiter, address, 1,
					       FUTEX_BITSET_MATCH_ANY, timeout,
					       iteration != 0);
		KUNIT_ASSERT_TRUE(
			test, wait_for_completion_timeout(&waiter.started,
							  FUTEX_TEST_TIMEOUT));
		msleep(20);
		KUNIT_EXPECT_EQ(test, 0, send_sig(SIGUSR1, task, 1));
		KUNIT_ASSERT_TRUE(
			test, wait_for_completion_timeout(&waiter.done,
							  FUTEX_TEST_TIMEOUT));
		KUNIT_EXPECT_EQ(test, expected, waiter.ret);
		futex_test_stop_waiters(test, &task, 1);
	}
}

static void futex_test_repeat(struct kunit *test)
{
	unsigned long address;
	u32 __user *uaddr;
	unsigned int iteration;

	address = futex_test_map(test, 1);
	uaddr = (u32 __user *)address;
	for (iteration = 0; iteration < FUTEX_TEST_REPEATS; iteration++) {
		struct futex_test_waiter waiter;
		struct task_struct *task;
		int woken;

		task = futex_test_start_waiter(test, &waiter, address, 1,
					       FUTEX_BITSET_MATCH_ANY, 0,
					       false);
		KUNIT_ASSERT_TRUE(
			test, wait_for_completion_timeout(&waiter.started,
							  FUTEX_TEST_TIMEOUT));
		woken = futex_test_wake_until_done(test, uaddr, 1, &waiter, 1);
		KUNIT_ASSERT_TRUE(
			test, wait_for_completion_timeout(&waiter.done,
							  FUTEX_TEST_TIMEOUT));
		KUNIT_EXPECT_GT(test, woken, 0);
		KUNIT_EXPECT_EQ(test, 0, waiter.ret);
		futex_test_stop_waiters(test, &task, 1);
	}
}

static void futex_test_wake_op(struct kunit *test)
{
	struct futex_test_waiter waiters[2];
	struct task_struct *tasks[2];
	unsigned long address1;
	unsigned long address2;
	u32 __user *uaddr1;
	u32 __user *uaddr2;
	u32 value;
	bool complete;
	int ret;

	address1 = futex_test_map(test, 1);
	address2 = futex_test_map(test, 2);
	uaddr1 = (u32 __user *)address1;
	uaddr2 = (u32 __user *)address2;
	tasks[0] = futex_test_start_waiter(test, &waiters[0], address1, 1,
					   FUTEX_BITSET_MATCH_ANY, 0, false);
	tasks[1] = futex_test_start_waiter(test, &waiters[1], address2, 2,
					   FUTEX_BITSET_MATCH_ANY, 0, false);
	complete = wait_for_completion_timeout(&waiters[0].started,
					       FUTEX_TEST_TIMEOUT);
	KUNIT_ASSERT_TRUE(test, complete);
	complete = wait_for_completion_timeout(&waiters[1].started,
					       FUTEX_TEST_TIMEOUT);
	KUNIT_ASSERT_TRUE(test, complete);
	msleep(20);

	ret = futex_wake_op(uaddr1, 0, uaddr2, 1, 1, (FUTEX_OP_SET << 28) | 2);
	KUNIT_EXPECT_EQ(test, 2, ret);
	complete = wait_for_completion_timeout(&waiters[0].done,
					       FUTEX_TEST_TIMEOUT);
	KUNIT_ASSERT_TRUE(test, complete);
	complete = wait_for_completion_timeout(&waiters[1].done,
					       FUTEX_TEST_TIMEOUT);
	KUNIT_ASSERT_TRUE(test, complete);
	KUNIT_EXPECT_EQ(test, 0, waiters[0].ret);
	KUNIT_EXPECT_EQ(test, 0, waiters[1].ret);
	KUNIT_ASSERT_EQ(test, 0, get_user(value, uaddr2));
	KUNIT_EXPECT_EQ(test, 0, value);
	futex_test_stop_waiters(test, tasks, ARRAY_SIZE(tasks));
}

#ifdef CONFIG_RUST_FUTEX_WAIT_WAKE
static void futex_test_wake_decisions(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 0, rust_futex_test_count(RUST_FUTEX_STAGE_COUNT));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_WAKE_SKIP,
			rust_futex_test_wake_entry(false, false, true));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_WAKE_SKIP,
			rust_futex_test_wake_entry(true, false, false));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_WAKE_REJECT,
			rust_futex_test_wake_entry(true, true, true));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_WAKE_TASK,
			rust_futex_test_wake_entry(true, false, true));
	KUNIT_EXPECT_TRUE(test, rust_futex_test_wake_limit(0, 0));
	KUNIT_EXPECT_TRUE(test, rust_futex_test_wake_limit(1, 1));
	KUNIT_EXPECT_FALSE(test, rust_futex_test_wake_limit(0, 1));
	KUNIT_EXPECT_FALSE(test, rust_futex_test_wake_limit(1, 2));
}

static void futex_test_wait_decisions(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_WAIT_WOKEN,
			rust_futex_test_wait_step(true, true, true));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_WAIT_TIMEOUT,
			rust_futex_test_wait_step(false, true, true));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_WAIT_SIGNAL,
			rust_futex_test_wait_step(false, false, true));
	KUNIT_EXPECT_EQ(test, RUST_FUTEX_WAIT_RETRY,
			rust_futex_test_wait_step(false, false, false));
}

static void futex_test_failure_injection(struct kunit *test)
{
	struct futex_test_waiter waiter;
	struct task_struct *task;
	unsigned long address;
	u32 __user *uaddr;

	address = futex_test_map(test, 1);
	uaddr = (u32 __user *)address;

	rust_futex_test_reset();
	rust_futex_test_fail_next(RUST_FUTEX_STAGE_WAKE_PENDING);
	KUNIT_EXPECT_EQ(test, 0,
			futex_wake(uaddr, 0, NULL, 1, FUTEX_BITSET_MATCH_ANY));
	KUNIT_EXPECT_EQ(test, 1, rust_futex_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_futex_test_count(RUST_FUTEX_STAGE_WAKE_PENDING));

	rust_futex_test_reset();
	rust_futex_test_fail_next(RUST_FUTEX_STAGE_WAIT_TIMEOUT);
	task = futex_test_start_waiter(test, &waiter, address, 1,
				       FUTEX_BITSET_MATCH_ANY,
				       ktime_get() + 20 * NSEC_PER_MSEC, true);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&waiter.started, FUTEX_TEST_TIMEOUT));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&waiter.done, FUTEX_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, -ETIMEDOUT, waiter.ret);
	KUNIT_EXPECT_EQ(test, 1, rust_futex_test_failure_count());
	KUNIT_EXPECT_GT(
		test, rust_futex_test_count(RUST_FUTEX_STAGE_WAIT_TIMEOUT), 0);
	KUNIT_EXPECT_GT(test, rust_futex_test_count(RUST_FUTEX_STAGE_TIMER), 0);
	futex_test_stop_waiters(test, &task, 1);
}

static void futex_test_wake_op_failure(struct kunit *test)
{
	unsigned long address;
	u32 __user *uaddr;

	address = futex_test_map(test, 0);
	uaddr = (u32 __user *)address;
	rust_futex_test_reset();
	rust_futex_test_fail_next(RUST_FUTEX_STAGE_WAKE_OP_ATOMIC);
	KUNIT_EXPECT_EQ(test, 0,
			futex_wake_op(uaddr, 0, uaddr, 1, 1,
				      FUTEX_OP_SET << 28));
	KUNIT_EXPECT_EQ(test, 1, rust_futex_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_futex_test_count(RUST_FUTEX_STAGE_WAKE_OP_ATOMIC));
	KUNIT_EXPECT_GT(test,
			rust_futex_test_count(RUST_FUTEX_STAGE_WAKE_OP_LOCKED),
			0);
	KUNIT_EXPECT_EQ(test,
			rust_futex_test_count(RUST_FUTEX_STAGE_WAKE_OP_COMMIT),
			1);
}
#endif

static struct kunit_case futex_wait_wake_test_cases[] = {
	KUNIT_CASE(futex_test_single_wake),
	KUNIT_CASE(futex_test_concurrent_limit),
	KUNIT_CASE(futex_test_timeout),
	KUNIT_CASE(futex_test_signal),
	KUNIT_CASE(futex_test_repeat),
	KUNIT_CASE(futex_test_wake_op),
#ifdef CONFIG_RUST_FUTEX_WAIT_WAKE
	KUNIT_CASE(futex_test_wake_decisions),
	KUNIT_CASE(futex_test_wait_decisions),
	KUNIT_CASE(futex_test_failure_injection),
	KUNIT_CASE(futex_test_wake_op_failure),
#endif
	{}
};

static struct kunit_suite futex_wait_wake_test_suite = {
	.name = "futex_wait_wake",
	.test_cases = futex_wait_wake_test_cases,
};

kunit_test_suite(futex_wait_wake_test_suite);

MODULE_DESCRIPTION("KUnit tests for futex wait and wake state machines");
MODULE_LICENSE("GPL");
