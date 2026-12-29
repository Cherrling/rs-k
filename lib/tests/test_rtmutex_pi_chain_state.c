// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/rtmutex.h>
#include <linux/rtmutex-pi-chain-rust.h>
#include <linux/sched.h>

#include "../../kernel/locking/rtmutex_common.h"

#define RTMUTEX_PI_CHAIN_TIMEOUT (5 * HZ)
#define RTMUTEX_PI_CHAIN_WORKERS 4

struct rtmutex_pi_chain_fixture {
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

struct rtmutex_pi_chain_concurrent {
	struct rtmutex_pi_chain_fixture fixtures[RTMUTEX_PI_CHAIN_WORKERS];
	struct task_struct *first_tasks[RTMUTEX_PI_CHAIN_WORKERS];
	struct task_struct *second_tasks[RTMUTEX_PI_CHAIN_WORKERS];
	struct task_struct *high_tasks[RTMUTEX_PI_CHAIN_WORKERS];
	int high_priorities[RTMUTEX_PI_CHAIN_WORKERS];
	struct rt_mutex first[RTMUTEX_PI_CHAIN_WORKERS];
	struct rt_mutex second[RTMUTEX_PI_CHAIN_WORKERS];
};

static int rtmutex_pi_chain_second_fn(void *data)
{
	struct rtmutex_pi_chain_fixture *fixture = data;

	rt_mutex_lock(fixture->second);
	complete(&fixture->second_started);
	wait_for_completion(&fixture->second_release);
	rt_mutex_unlock(fixture->second);
	complete(&fixture->second_done);

	while (!kthread_should_stop())
		schedule();

	return 0;
}

static int rtmutex_pi_chain_first_fn(void *data)
{
	struct rtmutex_pi_chain_fixture *fixture = data;

	rt_mutex_lock(fixture->first);
	complete(&fixture->first_started);
	rt_mutex_lock(fixture->second);
	complete(&fixture->second_acquired);
	wait_for_completion(&fixture->first_release);
	rt_mutex_unlock(fixture->second);
	rt_mutex_unlock(fixture->first);
	complete(&fixture->first_done);

	while (!kthread_should_stop())
		schedule();

	return 0;
}

static int rtmutex_pi_chain_high_fn(void *data)
{
	struct rtmutex_pi_chain_fixture *fixture = data;

	complete(&fixture->high_entered);
	rt_mutex_lock(fixture->first);
	rt_mutex_unlock(fixture->first);
	sched_set_normal(current, 0);
	complete(&fixture->high_done);

	while (!kthread_should_stop())
		schedule();

	return 0;
}

static struct task_struct *
rt_start_second(struct rtmutex_pi_chain_concurrent *state, unsigned int index)
{
	return kthread_run(rtmutex_pi_chain_second_fn, &state->fixtures[index],
			   "rtmutex-pi-chain-second");
}

static struct task_struct *
rt_start_first(struct rtmutex_pi_chain_concurrent *state, unsigned int index)
{
	return kthread_run(rtmutex_pi_chain_first_fn, &state->fixtures[index],
			   "rtmutex-pi-chain-first");
}

static struct task_struct *
rt_start_high(struct rtmutex_pi_chain_concurrent *state, unsigned int index)
{
	return kthread_create(rtmutex_pi_chain_high_fn, &state->fixtures[index],
			      "rtmutex-pi-chain-high");
}

static bool rtmutex_pi_chain_test_never_less(struct rb_node *left,
					     const struct rb_node *right)
{
	return false;
}

static void rtmutex_pi_chain_init(struct rtmutex_pi_chain_fixture *fixture,
				  struct rt_mutex *first,
				  struct rt_mutex *second)
{
	memset(fixture, 0, sizeof(*fixture));
	init_completion(&fixture->first_started);
	init_completion(&fixture->first_done);
	init_completion(&fixture->first_release);
	init_completion(&fixture->second_started);
	init_completion(&fixture->second_done);
	init_completion(&fixture->second_release);
	init_completion(&fixture->second_acquired);
	init_completion(&fixture->high_entered);
	init_completion(&fixture->high_done);
	fixture->first = first;
	fixture->second = second;
}

static bool rt_wait(struct completion *completion)
{
	return wait_for_completion_timeout(completion,
					   RTMUTEX_PI_CHAIN_TIMEOUT);
}

#ifdef CONFIG_RUST_RTMUTEX_PI_CHAIN_STATE
static u32 rt_chain_stage_count(unsigned int stage)
{
	return rust_rtmutex_pi_chain_state_test_count(stage);
}

static void rt_chain_present(struct kunit *test, unsigned int stage)
{
	u32 count;

	count = rt_chain_stage_count(stage);
	KUNIT_EXPECT_GT(test, count, 0);
}

static void rt_chain_absent(struct kunit *test, unsigned int stage)
{
	u32 count;

	count = rt_chain_stage_count(stage);
	KUNIT_EXPECT_EQ(test, 0, count);
}
#endif

static bool rt_chain_wait_blocked(struct task_struct *task)
{
	unsigned long deadline = jiffies + RTMUTEX_PI_CHAIN_TIMEOUT;

	do {
		if (READ_ONCE(task->pi_blocked_on))
			return true;
		schedule_timeout_interruptible(1);
	} while (time_before(jiffies, deadline));

	return false;
}

static bool rt_chain_wait_priority(struct task_struct *task, int priority)
{
	unsigned long deadline = jiffies + RTMUTEX_PI_CHAIN_TIMEOUT;

	do {
		if (READ_ONCE(task->prio) == priority)
			return true;
		schedule_timeout_interruptible(1);
	} while (time_before(jiffies, deadline));

	return false;
}

static void rt_chain_prepare(struct rt_mutex_waiter *waiter,
			     struct rt_mutex *lock, int priority)
{
	unsigned long flags;

	rt_mutex_init_waiter(waiter);
	waiter->task = current;
	waiter->lock = &lock->rtmutex;
	waiter->ww_ctx = NULL;
	waiter->tree.prio = priority;
	waiter->tree.deadline = current->dl.deadline;

	raw_spin_lock_irqsave(&lock->rtmutex.wait_lock, flags);
	rb_add_cached(&waiter->tree.entry, &lock->rtmutex.waiters,
		      rtmutex_pi_chain_test_never_less);
	raw_spin_unlock_irqrestore(&lock->rtmutex.wait_lock, flags);

	raw_spin_lock_irqsave(&current->pi_lock, flags);
	current->pi_blocked_on = waiter;
	raw_spin_unlock_irqrestore(&current->pi_lock, flags);
}

static void rt_chain_cleanup(struct rt_mutex_waiter *waiter,
			     struct rt_mutex *lock)
{
	unsigned long flags;

	raw_spin_lock_irqsave(&current->pi_lock, flags);
	current->pi_blocked_on = NULL;
	raw_spin_unlock_irqrestore(&current->pi_lock, flags);
	raw_spin_lock_irqsave(&lock->rtmutex.wait_lock, flags);
	rb_erase_cached(&waiter->tree.entry, &lock->rtmutex.waiters);
	RB_CLEAR_NODE(&waiter->tree.entry);
	raw_spin_unlock_irqrestore(&lock->rtmutex.wait_lock, flags);
}

static int rt_chain_run(struct task_struct *task, unsigned int chwalk,
			struct rt_mutex_base *orig_lock,
			struct rt_mutex_base *next_lock,
			struct rt_mutex_waiter *orig_waiter,
			struct task_struct *top_task)
{
	return rtmutex_pi_chain_test_run(task, chwalk, orig_lock, next_lock,
					 orig_waiter, top_task);
}

static int rtmutex_pi_chain_start(struct kunit *test,
				  struct rtmutex_pi_chain_fixture *fixture,
				  struct task_struct **first_task,
				  struct task_struct **second_task,
				  struct task_struct **high_task,
				  bool inject_failure)
{
	bool completed;
	int high_priority;

	*second_task = kthread_run(rtmutex_pi_chain_second_fn, fixture,
				   "rtmutex-pi-chain-second");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, *second_task);
	completed = rt_wait(&fixture->second_started);
	KUNIT_ASSERT_TRUE(test, completed);

	*first_task = kthread_run(rtmutex_pi_chain_first_fn, fixture,
				  "rtmutex-pi-chain-first");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, *first_task);
	completed = rt_wait(&fixture->first_started);
	KUNIT_ASSERT_TRUE(test, completed);
	completed = rt_chain_wait_blocked(*first_task);
	KUNIT_ASSERT_TRUE(test, completed);

	*high_task = kthread_create(rtmutex_pi_chain_high_fn, fixture,
				    "rtmutex-pi-chain-high");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, *high_task);
	sched_set_fifo(*high_task);
	high_priority = READ_ONCE((*high_task)->prio);

#ifdef CONFIG_RUST_RTMUTEX_PI_CHAIN_STATE
	if (inject_failure) {
		const u32 failure = RUST_RT_FAILURE_EXIT;

		rust_rtmutex_pi_chain_state_test_reset();
		rust_rtmutex_pi_chain_state_test_fail_next(failure);
	}
#endif

	KUNIT_ASSERT_EQ(test, 1, wake_up_process(*high_task));
	completed = rt_wait(&fixture->high_entered);
	KUNIT_ASSERT_TRUE(test, completed);
	completed = rt_chain_wait_blocked(*high_task);
	KUNIT_ASSERT_TRUE(test, completed);

	return high_priority;
}

static void rtmutex_pi_chain_finish(struct kunit *test,
				    struct rtmutex_pi_chain_fixture *fixture,
				    struct task_struct *first_task,
				    struct task_struct *second_task,
				    struct task_struct *high_task)
{
	bool completed;

	complete(&fixture->second_release);
	completed = rt_wait(&fixture->second_acquired);
	KUNIT_ASSERT_TRUE(test, completed);
	complete(&fixture->first_release);
	completed = rt_wait(&fixture->high_done);
	KUNIT_ASSERT_TRUE(test, completed);
	completed = rt_wait(&fixture->first_done);
	KUNIT_ASSERT_TRUE(test, completed);
	completed = rt_wait(&fixture->second_done);
	KUNIT_ASSERT_TRUE(test, completed);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(high_task));
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(first_task));
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(second_task));
}

static void rtmutex_pi_chain_state_priority_chain(struct kunit *test)
{
	struct rtmutex_pi_chain_fixture fixture;
	struct task_struct *first_task;
	struct task_struct *second_task;
	struct task_struct *high_task;
	int high_priority;
	bool boosted;
	DEFINE_RT_MUTEX(first);
	DEFINE_RT_MUTEX(second);

	rtmutex_pi_chain_init(&fixture, &first, &second);
#ifdef CONFIG_RUST_RTMUTEX_PI_CHAIN_STATE
	rust_rtmutex_pi_chain_state_test_reset();
#endif
	high_priority = rtmutex_pi_chain_start(test, &fixture, &first_task,
					       &second_task, &high_task, false);
	boosted = rt_chain_wait_priority(first_task, high_priority);
	KUNIT_EXPECT_TRUE(test, boosted);
	boosted = rt_chain_wait_priority(second_task, high_priority);
	KUNIT_EXPECT_TRUE(test, boosted);
#ifdef CONFIG_RUST_RTMUTEX_PI_CHAIN_STATE
	rt_chain_present(test, RUST_RT_STAGE_ENTRY);
	rt_chain_present(test, RUST_RT_STAGE_WAITER_LOAD);
	rt_chain_present(test, RUST_RT_STAGE_REQUEUE_DEQUEUE);
	rt_chain_present(test, RUST_RT_STAGE_REQUEUE_ENQUEUE);
	rt_chain_present(test, RUST_RT_STAGE_PI_REPUBLISH);
#endif
	rtmutex_pi_chain_finish(test, &fixture, first_task, second_task,
				high_task);
}

static void rtmutex_pi_chain_state_failure_recovery(struct kunit *test)
{
	struct rtmutex_pi_chain_fixture fixture;
	struct task_struct *first_task;
	struct task_struct *second_task;
	struct task_struct *high_task;
	int high_priority;
	DEFINE_RT_MUTEX(first);
	DEFINE_RT_MUTEX(second);

	rtmutex_pi_chain_init(&fixture, &first, &second);
	high_priority = rtmutex_pi_chain_start(test, &fixture, &first_task,
					       &second_task, &high_task, true);
#ifdef CONFIG_RUST_RTMUTEX_PI_CHAIN_STATE
	{
		u32 failure_count;

		failure_count =
			rust_rtmutex_pi_chain_state_test_failure_count();
		KUNIT_EXPECT_EQ(test, 1, failure_count);
		rt_chain_present(test, RUST_RT_STAGE_CHAIN_CHECK);
	}
#else
	KUNIT_EXPECT_TRUE(test,
			  rt_chain_wait_priority(second_task, high_priority));
#endif
	rtmutex_pi_chain_finish(test, &fixture, first_task, second_task,
				high_task);

	rtmutex_pi_chain_init(&fixture, &first, &second);
	high_priority = rtmutex_pi_chain_start(test, &fixture, &first_task,
					       &second_task, &high_task, false);
	KUNIT_EXPECT_TRUE(test,
			  rt_chain_wait_priority(second_task, high_priority));
	rtmutex_pi_chain_finish(test, &fixture, first_task, second_task,
				high_task);
}

static void rtmutex_pi_chain_state_chain_exit(struct kunit *test)
{
	unsigned int iteration;
	DEFINE_RT_MUTEX(lock);
	DEFINE_RT_MUTEX(other);

	for (iteration = 0; iteration < 2; iteration++) {
		struct rt_mutex_base *next_lock;
		struct rt_mutex_waiter waiter;
		int ret;

		rt_chain_prepare(&waiter, &lock, DEFAULT_PRIO);
		next_lock = iteration ? &other.rtmutex : &lock.rtmutex;
#ifdef CONFIG_RUST_RTMUTEX_PI_CHAIN_STATE
		rust_rtmutex_pi_chain_state_test_reset();
#endif
		get_task_struct(current);
		ret = rt_chain_run(current, RUST_RTMUTEX_PI_CHAIN_MIN, NULL,
				   next_lock, NULL, current);
		KUNIT_EXPECT_EQ(test, 0, ret);
#ifdef CONFIG_RUST_RTMUTEX_PI_CHAIN_STATE
		rt_chain_present(test, RUST_RT_STAGE_ENTRY);
		rt_chain_present(test, RUST_RT_STAGE_COMPLETE);
		rt_chain_absent(test, RUST_RT_STAGE_REQUEUE_DEQUEUE);
		if (iteration)
			rt_chain_absent(test, RUST_RT_STAGE_PRIORITY_CHECK);
		else
			rt_chain_present(test, RUST_RT_STAGE_PRIORITY_CHECK);
#endif
		rt_chain_cleanup(&waiter, &lock);
	}
}

static void rtmutex_pi_chain_state_ownerless_requeue(struct kunit *test)
{
	struct rt_mutex_waiter waiter;
	struct rt_mutex_waiter *top;
	unsigned long flags;
	int ret;
	DEFINE_RT_MUTEX(lock);

	rt_chain_prepare(&waiter, &lock, DEFAULT_PRIO - 1);
#ifdef CONFIG_RUST_RTMUTEX_PI_CHAIN_STATE
	rust_rtmutex_pi_chain_state_test_reset();
#endif
	get_task_struct(current);
	ret = rt_chain_run(current, RUST_RTMUTEX_PI_CHAIN_MIN, NULL,
			   &lock.rtmutex, NULL, current);
	KUNIT_EXPECT_EQ(test, 0, ret);
#ifdef CONFIG_RUST_RTMUTEX_PI_CHAIN_STATE
	rt_chain_present(test, RUST_RT_STAGE_ENTRY);
	rt_chain_present(test, RUST_RT_STAGE_REQUEUE_DEQUEUE);
	rt_chain_present(test, RUST_RT_STAGE_REQUEUE_UPDATE);
	rt_chain_present(test, RUST_RT_STAGE_REQUEUE_ENQUEUE);
	rt_chain_present(test, RUST_RT_STAGE_OWNERLESS);
	rt_chain_present(test, RUST_RT_STAGE_COMPLETE);
#endif
	raw_spin_lock_irqsave(&lock.rtmutex.wait_lock, flags);
	top = rt_mutex_top_waiter(&lock.rtmutex);
	raw_spin_unlock_irqrestore(&lock.rtmutex.wait_lock, flags);
	KUNIT_EXPECT_PTR_EQ(test, top, &waiter);
	KUNIT_EXPECT_EQ(test, DEFAULT_PRIO, waiter.tree.prio);
	rt_chain_cleanup(&waiter, &lock);
}

static void rtmutex_pi_chain_state_deadlock_cleanup(struct kunit *test)
{
	unsigned int iteration;
	DEFINE_RT_MUTEX(orig);
	DEFINE_RT_MUTEX(blocked);

	for (iteration = 0; iteration < 3; iteration++) {
		struct rt_mutex_waiter current_waiter;
		struct rt_mutex_waiter orig_waiter;
		unsigned long flags;
		int ret;

		rt_mutex_init_waiter(&orig_waiter);
		orig_waiter.task = current;
		orig_waiter.lock = &orig.rtmutex;
		orig_waiter.ww_ctx = NULL;
		orig_waiter.tree.prio = DEFAULT_PRIO;
		orig_waiter.tree.deadline = current->dl.deadline;
		orig_waiter.pi_tree.prio = DEFAULT_PRIO;
		orig_waiter.pi_tree.deadline = current->dl.deadline;

		rt_mutex_init_waiter(&current_waiter);
		current_waiter.task = current;
		current_waiter.lock = &blocked.rtmutex;
		current_waiter.ww_ctx = NULL;
		current_waiter.tree.prio = DEFAULT_PRIO;
		current_waiter.tree.deadline = current->dl.deadline;

		raw_spin_lock_irqsave(&orig.rtmutex.wait_lock, flags);
		orig.rtmutex.owner =
			(void *)((unsigned long)current | RT_MUTEX_HAS_WAITERS);
		rb_add_cached(&orig_waiter.tree.entry, &orig.rtmutex.waiters,
			      rtmutex_pi_chain_test_never_less);
		raw_spin_unlock_irqrestore(&orig.rtmutex.wait_lock, flags);

		raw_spin_lock_irqsave(&blocked.rtmutex.wait_lock, flags);
		blocked.rtmutex.owner =
			(void *)((unsigned long)current | RT_MUTEX_HAS_WAITERS);
		rb_add_cached(&current_waiter.tree.entry,
			      &blocked.rtmutex.waiters,
			      rtmutex_pi_chain_test_never_less);
		raw_spin_unlock_irqrestore(&blocked.rtmutex.wait_lock, flags);

		raw_spin_lock_irqsave(&current->pi_lock, flags);
		KUNIT_EXPECT_TRUE(test,
				  RB_EMPTY_ROOT(&current->pi_waiters.rb_root));
		rb_add_cached(&orig_waiter.pi_tree.entry, &current->pi_waiters,
			      rtmutex_pi_chain_test_never_less);
		current->pi_blocked_on = &current_waiter;
		raw_spin_unlock_irqrestore(&current->pi_lock, flags);
#ifdef CONFIG_RUST_RTMUTEX_PI_CHAIN_STATE
		rust_rtmutex_pi_chain_state_test_reset();
#endif
		get_task_struct(current);
		ret = rt_chain_run(current, RUST_RTMUTEX_PI_CHAIN_FULL,
				   &orig.rtmutex, &blocked.rtmutex,
				   &orig_waiter, current);
		KUNIT_EXPECT_EQ(test, -EDEADLK, ret);
#ifdef CONFIG_RUST_RTMUTEX_PI_CHAIN_STATE
		{
			const u32 complete_stage = RUST_RT_STAGE_COMPLETE;
			const u32 deadlock_stage = RUST_RT_STAGE_DEADLOCK_CHECK;
			u32 failure_count;

			rt_chain_present(test, deadlock_stage);
			rt_chain_present(test, complete_stage);
			failure_count =
				rust_rtmutex_pi_chain_state_test_failure_count();
			KUNIT_EXPECT_EQ(test, 0, failure_count);
		}
#endif

		raw_spin_lock_irqsave(&current->pi_lock, flags);
		current->pi_blocked_on = NULL;
		rb_erase_cached(&orig_waiter.pi_tree.entry,
				&current->pi_waiters);
		RB_CLEAR_NODE(&orig_waiter.pi_tree.entry);
		raw_spin_unlock_irqrestore(&current->pi_lock, flags);

		raw_spin_lock_irqsave(&orig.rtmutex.wait_lock, flags);
		orig.rtmutex.owner = NULL;
		rb_erase_cached(&orig_waiter.tree.entry, &orig.rtmutex.waiters);
		RB_CLEAR_NODE(&orig_waiter.tree.entry);
		raw_spin_unlock_irqrestore(&orig.rtmutex.wait_lock, flags);

		raw_spin_lock_irqsave(&blocked.rtmutex.wait_lock, flags);
		blocked.rtmutex.owner = NULL;
		rb_erase_cached(&current_waiter.tree.entry,
				&blocked.rtmutex.waiters);
		RB_CLEAR_NODE(&current_waiter.tree.entry);
		raw_spin_unlock_irqrestore(&blocked.rtmutex.wait_lock, flags);
	}
}

static void rtmutex_pi_chain_state_repeated_reuse(struct kunit *test)
{
	unsigned int iteration;

	for (iteration = 0; iteration < 3; iteration++) {
		struct rtmutex_pi_chain_fixture fixture;
		struct task_struct *first_task;
		struct task_struct *second_task;
		struct task_struct *high_task;
		int high_priority;
		bool boosted;
		DEFINE_RT_MUTEX(first);
		DEFINE_RT_MUTEX(second);

		rtmutex_pi_chain_init(&fixture, &first, &second);
		high_priority =
			rtmutex_pi_chain_start(test, &fixture, &first_task,
					       &second_task, &high_task, false);
		boosted = rt_chain_wait_priority(second_task, high_priority);
		KUNIT_EXPECT_TRUE(test, boosted);
		rtmutex_pi_chain_finish(test, &fixture, first_task, second_task,
					high_task);
	}
}

static void rtmutex_pi_chain_state_concurrent_four_workers(struct kunit *test)
{
	struct rtmutex_pi_chain_concurrent *state;
	unsigned int index;

	state = kunit_kzalloc(test, sizeof(*state), GFP_KERNEL);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, state);

	for (index = 0; index < RTMUTEX_PI_CHAIN_WORKERS; index++) {
		rt_mutex_init(&state->first[index]);
		rt_mutex_init(&state->second[index]);
		rtmutex_pi_chain_init(&state->fixtures[index],
				      &state->first[index],
				      &state->second[index]);
		state->second_tasks[index] = rt_start_second(state, index);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, state->second_tasks[index]);
	}

	for (index = 0; index < RTMUTEX_PI_CHAIN_WORKERS; index++) {
		bool completed;

		completed = rt_wait(&state->fixtures[index].second_started);
		KUNIT_ASSERT_TRUE(test, completed);
		state->first_tasks[index] = rt_start_first(state, index);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, state->first_tasks[index]);
	}

	for (index = 0; index < RTMUTEX_PI_CHAIN_WORKERS; index++) {
		bool blocked;
		bool completed;

		completed = rt_wait(&state->fixtures[index].first_started);
		KUNIT_ASSERT_TRUE(test, completed);
		blocked = rt_chain_wait_blocked(state->first_tasks[index]);
		KUNIT_ASSERT_TRUE(test, blocked);
		state->high_tasks[index] = rt_start_high(state, index);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, state->high_tasks[index]);
		sched_set_fifo(state->high_tasks[index]);
		state->high_priorities[index] =
			READ_ONCE(state->high_tasks[index]->prio);
		KUNIT_ASSERT_EQ(test, 1,
				wake_up_process(state->high_tasks[index]));
	}

	for (index = 0; index < RTMUTEX_PI_CHAIN_WORKERS; index++) {
		bool first_boosted;
		bool second_boosted;
		bool blocked;
		bool completed;

		completed = rt_wait(&state->fixtures[index].high_entered);
		KUNIT_ASSERT_TRUE(test, completed);
		blocked = rt_chain_wait_blocked(state->high_tasks[index]);
		KUNIT_ASSERT_TRUE(test, blocked);
		first_boosted =
			rt_chain_wait_priority(state->first_tasks[index],
					       state->high_priorities[index]);
		KUNIT_EXPECT_TRUE(test, first_boosted);
		second_boosted =
			rt_chain_wait_priority(state->second_tasks[index],
					       state->high_priorities[index]);
		KUNIT_EXPECT_TRUE(test, second_boosted);
	}

	for (index = 0; index < RTMUTEX_PI_CHAIN_WORKERS; index++)
		complete(&state->fixtures[index].second_release);

	for (index = 0; index < RTMUTEX_PI_CHAIN_WORKERS; index++) {
		bool completed;

		completed = rt_wait(&state->fixtures[index].second_acquired);
		KUNIT_ASSERT_TRUE(test, completed);
	}

	for (index = 0; index < RTMUTEX_PI_CHAIN_WORKERS; index++)
		complete(&state->fixtures[index].first_release);

	for (index = 0; index < RTMUTEX_PI_CHAIN_WORKERS; index++) {
		bool completed;

		completed = rt_wait(&state->fixtures[index].high_done);
		KUNIT_ASSERT_TRUE(test, completed);
		completed = rt_wait(&state->fixtures[index].first_done);
		KUNIT_ASSERT_TRUE(test, completed);
		completed = rt_wait(&state->fixtures[index].second_done);
		KUNIT_ASSERT_TRUE(test, completed);
	}

	for (index = 0; index < RTMUTEX_PI_CHAIN_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0,
				kthread_stop(state->high_tasks[index]));
		KUNIT_EXPECT_EQ(test, 0,
				kthread_stop(state->first_tasks[index]));
		KUNIT_EXPECT_EQ(test, 0,
				kthread_stop(state->second_tasks[index]));
	}
}

static struct kunit_case rtmutex_pi_chain_state_test_cases[] = {
	KUNIT_CASE(rtmutex_pi_chain_state_priority_chain),
	KUNIT_CASE(rtmutex_pi_chain_state_failure_recovery),
	KUNIT_CASE(rtmutex_pi_chain_state_chain_exit),
	KUNIT_CASE(rtmutex_pi_chain_state_ownerless_requeue),
	KUNIT_CASE(rtmutex_pi_chain_state_deadlock_cleanup),
	KUNIT_CASE(rtmutex_pi_chain_state_repeated_reuse),
	KUNIT_CASE_SLOW(rtmutex_pi_chain_state_concurrent_four_workers),
	{}
};

static struct kunit_suite rtmutex_pi_chain_state_test_suite = {
	.name = "rtmutex_pi_chain_state",
	.test_cases = rtmutex_pi_chain_state_test_cases,
};

kunit_test_suite(rtmutex_pi_chain_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for RT-mutex PI-chain state");
MODULE_LICENSE("GPL");
