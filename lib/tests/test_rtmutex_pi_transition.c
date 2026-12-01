// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/rtmutex.h>
#include <linux/rtmutex-rust.h>
#include <linux/sched.h>

#define RTMUTEX_TEST_TIMEOUT (2 * HZ)
#define RTMUTEX_TEST_REPEATS 8

struct rtmutex_test_holder {
	struct completion started;
	struct completion release;
	struct completion done;
	struct rt_mutex *lock;
};

struct rtmutex_test_waiter {
	struct completion entered;
	struct completion acquired;
	struct completion done;
	struct rt_mutex *lock;
};

struct rtmutex_test_chain {
	struct rt_mutex *first;
	struct rt_mutex *second;
	struct completion first_started;
	struct completion first_done;
	struct completion first_release;
	struct completion second_started;
	struct completion second_done;
	struct completion second_release;
	struct completion second_acquired;
	struct completion high_entered;
	struct completion high_done;
};

static int rtmutex_test_holder_fn(void *data)
{
	struct rtmutex_test_holder *holder = data;

	rt_mutex_lock(holder->lock);
	complete(&holder->started);
	wait_for_completion(&holder->release);
	rt_mutex_unlock(holder->lock);
	complete(&holder->done);

	while (!kthread_should_stop())
		schedule();

	return 0;
}

static int rtmutex_test_waiter_fn(void *data)
{
	struct rtmutex_test_waiter *waiter = data;

	complete(&waiter->entered);
	rt_mutex_lock(waiter->lock);
	complete(&waiter->acquired);
	rt_mutex_unlock(waiter->lock);
	complete(&waiter->done);

	while (!kthread_should_stop())
		schedule();

	return 0;
}

static int rtmutex_test_second_fn(void *data)
{
	struct rtmutex_test_chain *chain = data;

	rt_mutex_lock(chain->second);
	complete(&chain->second_started);
	wait_for_completion(&chain->second_release);
	rt_mutex_unlock(chain->second);
	complete(&chain->second_done);

	while (!kthread_should_stop())
		schedule();

	return 0;
}

static int rtmutex_test_first_fn(void *data)
{
	struct rtmutex_test_chain *chain = data;

	rt_mutex_lock(chain->first);
	complete(&chain->first_started);
	rt_mutex_lock(chain->second);
	complete(&chain->second_acquired);
	wait_for_completion(&chain->first_release);
	rt_mutex_unlock(chain->first);
	complete(&chain->first_done);

	while (!kthread_should_stop())
		schedule();

	return 0;
}

static int rtmutex_test_high_fn(void *data)
{
	struct rtmutex_test_chain *chain = data;

	complete(&chain->high_entered);
	rt_mutex_lock(chain->first);
	rt_mutex_unlock(chain->first);
	complete(&chain->high_done);

	while (!kthread_should_stop())
		schedule();

	return 0;
}

static void rtmutex_test_init_holder(struct rtmutex_test_holder *holder,
				     struct rt_mutex *lock)
{
	memset(holder, 0, sizeof(*holder));
	init_completion(&holder->started);
	init_completion(&holder->release);
	init_completion(&holder->done);
	holder->lock = lock;
}

static struct task_struct *
rtmutex_test_start_holder(struct kunit *test,
			  struct rtmutex_test_holder *holder,
			  struct rt_mutex *lock)
{
	struct task_struct *task;

	rtmutex_test_init_holder(holder, lock);
	task = kthread_run(rtmutex_test_holder_fn, holder, "rtmutex-holder");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	KUNIT_ASSERT_TRUE(test,
			  wait_for_completion_timeout(&holder->started,
						      RTMUTEX_TEST_TIMEOUT));

	return task;
}

static void rtmutex_test_finish_holder(struct kunit *test,
				       struct task_struct *task,
				       struct rtmutex_test_holder *holder)
{
	complete(&holder->release);
	KUNIT_EXPECT_TRUE(test, wait_for_completion_timeout(
					&holder->done, RTMUTEX_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(task));
}

static bool rtmutex_test_wait_blocked(struct task_struct *task)
{
	unsigned long deadline = jiffies + RTMUTEX_TEST_TIMEOUT;

	do {
		if (READ_ONCE(task->pi_blocked_on))
			return true;
		schedule_timeout_interruptible(1);
	} while (time_before(jiffies, deadline));

	return false;
}

static bool rtmutex_test_wait_priority(struct task_struct *task, int priority)
{
	unsigned long deadline = jiffies + RTMUTEX_TEST_TIMEOUT;

	do {
		if (READ_ONCE(task->prio) == priority)
			return true;
		schedule_timeout_interruptible(1);
	} while (time_before(jiffies, deadline));

	return false;
}

static void rtmutex_test_trylock_unlock(struct kunit *test)
{
	DEFINE_RT_MUTEX(lock);

	KUNIT_EXPECT_EQ(test, 1, rt_mutex_trylock(&lock));
	rt_mutex_unlock(&lock);
}

static void rtmutex_test_contended_trylock(struct kunit *test)
{
	struct rtmutex_test_holder holder;
	struct task_struct *task;
	DEFINE_RT_MUTEX(lock);

	task = rtmutex_test_start_holder(test, &holder, &lock);
	KUNIT_EXPECT_EQ(test, 0, rt_mutex_trylock(&lock));
	rtmutex_test_finish_holder(test, task, &holder);
}

static void rtmutex_test_block_wake(struct kunit *test)
{
	struct rtmutex_test_holder holder;
	struct rtmutex_test_waiter waiter;
	struct task_struct *holder_task;
	struct task_struct *waiter_task;
	DEFINE_RT_MUTEX(lock);

	holder_task = rtmutex_test_start_holder(test, &holder, &lock);
#ifdef CONFIG_RUST_RTMUTEX_PI_TRANSITION
	rust_rtmutex_pi_transition_test_reset();
#endif
	memset(&waiter, 0, sizeof(waiter));
	init_completion(&waiter.entered);
	init_completion(&waiter.acquired);
	init_completion(&waiter.done);
	waiter.lock = &lock;
	waiter_task =
		kthread_run(rtmutex_test_waiter_fn, &waiter, "rtmutex-waiter");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, waiter_task);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&waiter.entered, RTMUTEX_TEST_TIMEOUT));
	KUNIT_ASSERT_TRUE(test, rtmutex_test_wait_blocked(waiter_task));

	complete(&holder.release);
	KUNIT_ASSERT_TRUE(test,
			  wait_for_completion_timeout(&waiter.acquired,
						      RTMUTEX_TEST_TIMEOUT));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
					&waiter.done, RTMUTEX_TEST_TIMEOUT));
	KUNIT_EXPECT_TRUE(test, wait_for_completion_timeout(
					&holder.done, RTMUTEX_TEST_TIMEOUT));
#ifdef CONFIG_RUST_RTMUTEX_PI_TRANSITION
	KUNIT_EXPECT_GT(test,
			rust_rtmutex_pi_transition_test_count(
				RUST_RTMUTEX_STAGE_DEQUEUE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_rtmutex_pi_transition_test_count(
				RUST_RTMUTEX_STAGE_TASK_LOCK),
			0);
	KUNIT_EXPECT_GT(test,
			rust_rtmutex_pi_transition_test_count(
				RUST_RTMUTEX_STAGE_SET_OWNER),
			0);
#endif
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(waiter_task));
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(holder_task));
}

static void rtmutex_test_priority_chain(struct kunit *test)
{
	struct rtmutex_test_chain chain;
	struct task_struct *first_task;
	struct task_struct *second_task;
	struct task_struct *high_task;
	int high_priority;
	DEFINE_RT_MUTEX(first);
	DEFINE_RT_MUTEX(second);

	memset(&chain, 0, sizeof(chain));
	init_completion(&chain.first_started);
	init_completion(&chain.first_done);
	init_completion(&chain.first_release);
	init_completion(&chain.second_started);
	init_completion(&chain.second_done);
	init_completion(&chain.second_release);
	init_completion(&chain.second_acquired);
	init_completion(&chain.high_entered);
	init_completion(&chain.high_done);
	chain.first = &first;
	chain.second = &second;

	second_task = kthread_run(rtmutex_test_second_fn, &chain,
				  "rtmutex-chain-second");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, second_task);
	KUNIT_ASSERT_TRUE(test,
			  wait_for_completion_timeout(&chain.second_started,
						      RTMUTEX_TEST_TIMEOUT));

	first_task = kthread_run(rtmutex_test_first_fn, &chain,
				 "rtmutex-chain-first");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, first_task);
	KUNIT_ASSERT_TRUE(test,
			  wait_for_completion_timeout(&chain.first_started,
						      RTMUTEX_TEST_TIMEOUT));
	KUNIT_ASSERT_TRUE(test, rtmutex_test_wait_blocked(first_task));

	high_task = kthread_create(rtmutex_test_high_fn, &chain,
				   "rtmutex-chain-high");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, high_task);
	sched_set_fifo(high_task);
	high_priority = READ_ONCE(high_task->prio);
	KUNIT_EXPECT_EQ(test, 1, wake_up_process(high_task));
	KUNIT_ASSERT_TRUE(test,
			  wait_for_completion_timeout(&chain.high_entered,
						      RTMUTEX_TEST_TIMEOUT));
	KUNIT_ASSERT_TRUE(test, rtmutex_test_wait_blocked(high_task));
	KUNIT_EXPECT_TRUE(test, rtmutex_test_wait_priority(first_task,
							   high_priority));
	KUNIT_EXPECT_TRUE(test, rtmutex_test_wait_priority(second_task,
							   high_priority));

	complete(&chain.second_release);
	KUNIT_ASSERT_TRUE(test,
			  wait_for_completion_timeout(&chain.second_acquired,
						      RTMUTEX_TEST_TIMEOUT));
	complete(&chain.first_release);
	KUNIT_ASSERT_TRUE(test,
			  wait_for_completion_timeout(&chain.high_done,
						      RTMUTEX_TEST_TIMEOUT));
	KUNIT_ASSERT_TRUE(test,
			  wait_for_completion_timeout(&chain.first_done,
						      RTMUTEX_TEST_TIMEOUT));
	KUNIT_ASSERT_TRUE(test,
			  wait_for_completion_timeout(&chain.second_done,
						      RTMUTEX_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(high_task));
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(first_task));
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(second_task));
}

static void rtmutex_test_repeat(struct kunit *test)
{
	struct rtmutex_test_holder holder;
	struct task_struct *task;
	unsigned int iteration;
	DEFINE_RT_MUTEX(lock);

	task = rtmutex_test_start_holder(test, &holder, &lock);
	for (iteration = 0; iteration < RTMUTEX_TEST_REPEATS; iteration++)
		KUNIT_EXPECT_EQ(test, 0, rt_mutex_trylock(&lock));
	rtmutex_test_finish_holder(test, task, &holder);
}

#ifdef CONFIG_RUST_RTMUTEX_PI_TRANSITION
static void rtmutex_test_transition_empty(struct kunit *test)
{
	DEFINE_RT_MUTEX(lock);

	rust_rtmutex_pi_transition_test_reset();
	KUNIT_EXPECT_EQ(test, RUST_RTMUTEX_TAKE_ACQUIRED,
			rust_helper_rtmutex_pi_transition_test_run(
				&lock.rtmutex, current, false));
	KUNIT_EXPECT_PTR_EQ(test, current, rt_mutex_owner(&lock.rtmutex));
	KUNIT_EXPECT_GT(
		test,
		rust_rtmutex_pi_transition_test_count(RUST_RTMUTEX_STAGE_ENTRY),
		0);
	KUNIT_EXPECT_GT(test,
			rust_rtmutex_pi_transition_test_count(
				RUST_RTMUTEX_STAGE_SET_OWNER),
			0);
	rt_mutex_unlock(&lock);
}

static void rtmutex_test_decisions(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test, rust_rtmutex_pi_transition_test_steal_action(
					50, 10, 60, 20, false));
	KUNIT_EXPECT_FALSE(test, rust_rtmutex_pi_transition_test_steal_action(
					 60, 10, 50, 20, true));
	KUNIT_EXPECT_TRUE(test, rust_rtmutex_pi_transition_test_steal_action(
					-2, 10, -1, 20, false));
	KUNIT_EXPECT_FALSE(test, rust_rtmutex_pi_transition_test_steal_action(
					 -1, 30, -2, 20, true));
	KUNIT_EXPECT_FALSE(test, rust_rtmutex_pi_transition_test_steal_action(
					 120, 10, 120, 20, false));
	KUNIT_EXPECT_TRUE(test, rust_rtmutex_pi_transition_test_steal_action(
					120, 10, 120, 20, true));
	KUNIT_EXPECT_FALSE(test, rust_rtmutex_pi_transition_test_steal_action(
					 50, 10, 50, 20, true));
}

static void rtmutex_test_failure_injection(struct kunit *test)
{
	DEFINE_RT_MUTEX(lock);

	rust_rtmutex_pi_transition_test_reset();
	rust_rtmutex_pi_transition_test_fail_next(RUST_RTMUTEX_STAGE_OWNER);
	KUNIT_EXPECT_EQ(test, RUST_RTMUTEX_TAKE_FAILED,
			rust_helper_rtmutex_pi_transition_test_run(
				&lock.rtmutex, current, false));
	KUNIT_EXPECT_EQ(test, 1,
			rust_rtmutex_pi_transition_test_failure_count());
	KUNIT_EXPECT_GT(
		test,
		rust_rtmutex_pi_transition_test_count(RUST_RTMUTEX_STAGE_ENTRY),
		0);
	KUNIT_EXPECT_GT(
		test,
		rust_rtmutex_pi_transition_test_count(RUST_RTMUTEX_STAGE_OWNER),
		0);
}
#endif

static struct kunit_case rtmutex_test_cases[] = {
	KUNIT_CASE(rtmutex_test_trylock_unlock),
	KUNIT_CASE(rtmutex_test_contended_trylock),
	KUNIT_CASE(rtmutex_test_block_wake),
	KUNIT_CASE(rtmutex_test_priority_chain),
	KUNIT_CASE(rtmutex_test_repeat),
#ifdef CONFIG_RUST_RTMUTEX_PI_TRANSITION
	KUNIT_CASE(rtmutex_test_transition_empty),
	KUNIT_CASE(rtmutex_test_decisions),
	KUNIT_CASE(rtmutex_test_failure_injection),
#endif
	{}
};

static struct kunit_suite rtmutex_test_suite = {
	.name = "rtmutex_pi_transition",
	.test_cases = rtmutex_test_cases,
};

kunit_test_suite(rtmutex_test_suite);

MODULE_DESCRIPTION("KUnit tests for RT-mutex PI transitions");
MODULE_LICENSE("GPL");
