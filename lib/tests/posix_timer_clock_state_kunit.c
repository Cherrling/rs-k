// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/hrtimer.h>
#include <linux/kthread.h>
#include <linux/posix-timer-clock-state-rust.h>
#include <linux/sched.h>
#include <linux/sched/signal.h>
#include <linux/spinlock.h>
#include <linux/timekeeping.h>

#define PT_WORKERS 4
#define PT_ROUNDS 64
#define PT_MS 1000000LL

#ifdef CONFIG_RUST_POSIX_TIMER_CLOCK_STATE
static void pt_reset_targets(void *data)
{
	(void)data;
	rust_posix_timer_clock_state_test_reset();
}
#endif

static void pt_cleanup_timer(void *data)
{
	struct k_itimer *timer = data;

	posix_timer_clock_state_test_cleanup_timer(timer);
}

static struct k_itimer *pt_alloc_timer(struct kunit *test, clockid_t clock,
				       s64 interval, int sigev_notify)
{
	struct k_itimer *timer;
	int ret;

	timer = kunit_kzalloc(test, sizeof(*timer), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, timer);
	posix_timer_clock_state_test_init_timer(timer, clock, interval,
						sigev_notify);
	ret = kunit_add_action_or_reset(test, pt_cleanup_timer, timer);
	KUNIT_ASSERT_EQ(test, 0, ret);
	return timer;
}

static void pt_future_setting(struct itimerspec64 *setting, s64 value_ns,
			      s64 interval_ns)
{
	ktime_t now = ktime_get();

	setting->it_value = ktime_to_timespec64(
		ktime_add_safe(now, ktime_set(0, value_ns)));
	setting->it_interval = ktime_to_timespec64(ktime_set(0, interval_ns));
}

static void pt_test_clock_selection(struct kunit *test)
{
	clockid_t process_clock = make_process_cpuclock(1, CPUCLOCK_SCHED);

	KUNIT_EXPECT_PTR_EQ(test,
			    posix_timer_clock_state_test_select(CLOCK_REALTIME),
			    posix_timer_clock_state_test_clock_realtime());
	KUNIT_EXPECT_PTR_EQ(
		test, posix_timer_clock_state_test_select(CLOCK_MONOTONIC),
		posix_timer_clock_state_test_clock_monotonic());
	KUNIT_EXPECT_PTR_EQ(
		test, posix_timer_clock_state_test_select(fd_to_clockid(7)),
		posix_timer_clock_state_test_clock_dynamic());
	KUNIT_EXPECT_PTR_EQ(test,
			    posix_timer_clock_state_test_select(process_clock),
			    posix_timer_clock_state_test_clock_cpu());
	KUNIT_EXPECT_PTR_EQ(test, posix_timer_clock_state_test_select(-1),
			    posix_timer_clock_state_test_clock_cpu());
	KUNIT_EXPECT_NULL(test, posix_timer_clock_state_test_select(128));
}

static void pt_test_common_set_get_del(struct kunit *test)
{
	struct itimerspec64 *new_setting, *old_setting, current_spec;
	struct k_itimer *timer, *none_timer;
	unsigned long flags;
	int ret;

	timer = pt_alloc_timer(test, CLOCK_REALTIME, 0, SIGEV_SIGNAL);
	new_setting = kunit_kzalloc(test, sizeof(*new_setting), GFP_KERNEL);
	old_setting = kunit_kzalloc(test, sizeof(*old_setting), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, new_setting);
	KUNIT_ASSERT_NOT_NULL(test, old_setting);

	pt_future_setting(new_setting, 200 * PT_MS, 50 * PT_MS);
	spin_lock_irqsave(&timer->it_lock, flags);
	ret = common_timer_set(timer, 0, new_setting, old_setting);
	spin_unlock_irqrestore(&timer->it_lock, flags);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, RUST_POSIX_TIMER_CLOCK_ARMED, timer->it_status);
	KUNIT_EXPECT_EQ(test, 50 * PT_MS, timer->it_interval);
	KUNIT_EXPECT_EQ(test, 0, old_setting->it_value.tv_sec);
	KUNIT_EXPECT_EQ(test, 0, old_setting->it_value.tv_nsec);

	memset(&current_spec, 0, sizeof(current_spec));
	spin_lock_irqsave(&timer->it_lock, flags);
	common_timer_get(timer, &current_spec);
	spin_unlock_irqrestore(&timer->it_lock, flags);
	KUNIT_EXPECT_GT(test, timespec64_to_ktime(current_spec.it_value), 0);
	KUNIT_EXPECT_EQ(test, 50 * PT_MS,
			timespec64_to_ktime(current_spec.it_interval));

	new_setting->it_value = (struct timespec64){};
	new_setting->it_interval = (struct timespec64){};
	spin_lock_irqsave(&timer->it_lock, flags);
	ret = common_timer_set(timer, 0, new_setting, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, RUST_POSIX_TIMER_CLOCK_DISARMED,
			timer->it_status);
	KUNIT_EXPECT_EQ(test, 0, timer->it_interval);
	ret = common_timer_del(timer);
	spin_unlock_irqrestore(&timer->it_lock, flags);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, RUST_POSIX_TIMER_CLOCK_DISARMED,
			timer->it_status);

	none_timer = pt_alloc_timer(test, CLOCK_MONOTONIC, 0, SIGEV_NONE);
	new_setting->it_value = ktime_to_timespec64(
		ktime_sub(ktime_get(), ktime_set(0, 10 * PT_MS)));
	new_setting->it_interval = (struct timespec64){};
	spin_lock_irqsave(&none_timer->it_lock, flags);
	ret = common_timer_set(none_timer, TIMER_ABSTIME, new_setting, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, RUST_POSIX_TIMER_CLOCK_ARMED,
			none_timer->it_status);
	memset(&current_spec, 0, sizeof(current_spec));
	common_timer_get(none_timer, &current_spec);
	spin_unlock_irqrestore(&none_timer->it_lock, flags);
	KUNIT_EXPECT_EQ(test, 0, current_spec.it_value.tv_sec);
	KUNIT_EXPECT_EQ(test, 0, current_spec.it_value.tv_nsec);
}

static void pt_test_queue_invalid(struct kunit *test)
{
	struct k_itimer *timer;
	unsigned long flags;

	timer = pt_alloc_timer(test, CLOCK_REALTIME, 25 * PT_MS, SIGEV_SIGNAL);
	posix_timer_clock_state_test_set_valid(timer, false);
	timer->it_status = RUST_POSIX_TIMER_CLOCK_ARMED;

	spin_lock_irqsave(&timer->it_lock, flags);
	posix_timer_queue_signal(timer);
	spin_unlock_irqrestore(&timer->it_lock, flags);
	KUNIT_EXPECT_EQ(test, RUST_POSIX_TIMER_CLOCK_ARMED, timer->it_status);
}

struct pt_worker {
	struct k_itimer *timer;
	struct completion started;
	struct completion done;
	struct completion *go;
	int ret;
};

struct pt_workers {
	struct completion go;
	struct pt_worker worker[PT_WORKERS];
	struct task_struct *task[PT_WORKERS];
};

static int pt_worker_fn(void *data)
{
	struct pt_worker *worker = data;
	struct itimerspec64 setting, current_spec;
	unsigned long flags;
	unsigned int round;
	int ret;

	complete(&worker->started);
	wait_for_completion(worker->go);
	worker->ret = 0;
	for (round = 0; round < PT_ROUNDS; round++) {
		pt_future_setting(&setting, 1000 * PT_MS, 0);
		spin_lock_irqsave(&worker->timer->it_lock, flags);
		ret = common_timer_set(worker->timer, 0, &setting, NULL);
		if (!ret &&
		    worker->timer->it_status != RUST_POSIX_TIMER_CLOCK_ARMED)
			ret = -EIO;
		memset(&current_spec, 0, sizeof(current_spec));
		if (!ret)
			common_timer_get(worker->timer, &current_spec);
		if (!ret && timespec64_to_ktime(current_spec.it_value) <= 0)
			ret = -EIO;
		if (!ret)
			ret = common_timer_del(worker->timer);
		if (!ret &&
		    worker->timer->it_status != RUST_POSIX_TIMER_CLOCK_DISARMED)
			ret = -EIO;
		spin_unlock_irqrestore(&worker->timer->it_lock, flags);
		if (ret) {
			worker->ret = ret;
			break;
		}
		cond_resched();
	}
	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return worker->ret;
}

static void pt_stop_workers(void *data)
{
	struct pt_workers *workers = data;
	unsigned int index;

	complete_all(&workers->go);
	for (index = 0; index < PT_WORKERS; index++) {
		if (workers->task[index]) {
			kthread_stop(workers->task[index]);
			workers->task[index] = NULL;
		}
	}
}

static void pt_test_concurrent_replacement(struct kunit *test)
{
	struct pt_workers *workers;
	unsigned int index;
	int ret;

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	init_completion(&workers->go);
	ret = kunit_add_action_or_reset(test, pt_stop_workers, workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	for (index = 0; index < PT_WORKERS; index++) {
		workers->worker[index].timer =
			pt_alloc_timer(test, CLOCK_REALTIME, 0, SIGEV_SIGNAL);
		init_completion(&workers->worker[index].started);
		init_completion(&workers->worker[index].done);
		workers->worker[index].go = &workers->go;
		workers->task[index] =
			kthread_create(pt_worker_fn, &workers->worker[index],
				       "pt-posix-worker-%u", index);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, workers->task[index]);
		wake_up_process(workers->task[index]);
	}

	for (index = 0; index < PT_WORKERS; index++)
		wait_for_completion(&workers->worker[index].started);
	complete_all(&workers->go);

	for (index = 0; index < PT_WORKERS; index++) {
		wait_for_completion(&workers->worker[index].done);
		ret = kthread_stop(workers->task[index]);
		workers->task[index] = NULL;
		KUNIT_EXPECT_EQ(test, 0, ret);
		KUNIT_EXPECT_EQ(test, RUST_POSIX_TIMER_CLOCK_DISARMED,
				workers->worker[index].timer->it_status);
	}
	kunit_remove_action(test, pt_stop_workers, workers);
}

#ifdef CONFIG_RUST_POSIX_TIMER_CLOCK_STATE

static void pt_test_native_create_and_migration(struct kunit *test)
{
	struct k_itimer *timer;
	ktime_t expires, remaining;
	unsigned long flags;
	int ret;

	timer = pt_alloc_timer(test, CLOCK_REALTIME, 50 * PT_MS, SIGEV_SIGNAL);
	ret = common_timer_create(timer);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_PTR_EQ(test, timer->kclock,
			    posix_timer_clock_state_test_clock_realtime());

	expires = ktime_add_safe(ktime_get_real(), ktime_set(0, 1000 * PT_MS));
	spin_lock_irqsave(&timer->it_lock, flags);
	KUNIT_EXPECT_TRUE(test,
			  common_hrtimer_arm(timer, expires, false, false));
	KUNIT_EXPECT_PTR_EQ(test, timer->kclock,
			    posix_timer_clock_state_test_clock_monotonic());
	remaining = common_hrtimer_remaining(timer, ktime_get());
	KUNIT_EXPECT_GT(test, remaining, 0);
	KUNIT_EXPECT_EQ(test, 1, common_hrtimer_try_to_cancel(timer));

	expires = ktime_add_safe(ktime_get_real(), ktime_set(0, 1000 * PT_MS));
	KUNIT_EXPECT_TRUE(test,
			  common_hrtimer_arm(timer, expires, true, false));
	KUNIT_EXPECT_PTR_EQ(test, timer->kclock,
			    posix_timer_clock_state_test_clock_realtime());
	KUNIT_EXPECT_EQ(test, 1, common_hrtimer_try_to_cancel(timer));
	spin_unlock_irqrestore(&timer->it_lock, flags);
	KUNIT_EXPECT_EQ(test, CLOCK_REALTIME, timer->it_clock);
}

static void pt_test_native_forward_and_rearm(struct kunit *test)
{
	struct k_itimer *timer;
	ktime_t now, expires;
	unsigned long flags;
	s64 overruns;
	int ret;

	timer = pt_alloc_timer(test, CLOCK_MONOTONIC, 50 * PT_MS, SIGEV_SIGNAL);
	ret = common_timer_create(timer);
	KUNIT_EXPECT_EQ(test, 0, ret);
	now = ktime_get();
	expires = ktime_sub(now, ktime_set(1, 0));
	spin_lock_irqsave(&timer->it_lock, flags);
	hrtimer_set_expires(&timer->it.real.timer, expires);
	overruns = common_hrtimer_forward(timer, now);
	KUNIT_EXPECT_GT(test, overruns, 0);
	KUNIT_EXPECT_GT(test, hrtimer_get_expires(&timer->it.real.timer), now);
	hrtimer_set_expires(&timer->it.real.timer,
			    ktime_sub(ktime_get(), ktime_set(1, 0)));
	KUNIT_EXPECT_TRUE(test, common_hrtimer_rearm(timer));
	KUNIT_EXPECT_GT(test, timer->it_overrun, 0);
	spin_unlock_irqrestore(&timer->it_lock, flags);
	KUNIT_EXPECT_EQ(test, 1, common_hrtimer_try_to_cancel(timer));
}

static int pt_trace_find(u32 code)
{
	u32 count = rust_posix_timer_clock_state_test_trace_count();
	u32 index;

	for (index = 0; index < count && index < 128; index++)
		if (rust_posix_timer_clock_state_test_trace_at(index) == code)
			return index;
	return -1;
}

static void pt_expect_trace_order(struct kunit *test, u32 before, u32 after)
{
	int first = pt_trace_find(before);
	int second = pt_trace_find(after);

	KUNIT_EXPECT_GE(test, first, 0);
	KUNIT_EXPECT_GE(test, second, 0);
	KUNIT_EXPECT_LT(test, first, second);
}

static void pt_test_native_queue_and_expiry(struct kunit *test)
{
	struct k_itimer *timer;
	unsigned long flags;
	int ret;

	timer = pt_alloc_timer(test, CLOCK_REALTIME, 50 * PT_MS, SIGEV_SIGNAL);
	posix_timer_clock_state_test_set_valid(timer, true);
	ret = kunit_add_action_or_reset(test, pt_reset_targets, NULL);
	KUNIT_ASSERT_EQ(test, 0, ret);
	rust_posix_timer_clock_state_test_reset();
	posix_timer_clock_state_test_set_active_timer(timer);

	timer->it_status = RUST_POSIX_TIMER_CLOCK_ARMED;
	spin_lock_irqsave(&timer->it_lock, flags);
	posix_timer_queue_signal(timer);
	spin_unlock_irqrestore(&timer->it_lock, flags);
	KUNIT_EXPECT_EQ(test, RUST_POSIX_TIMER_CLOCK_REQUEUE_PENDING,
			timer->it_status);
	KUNIT_EXPECT_GE(test,
			pt_trace_find(RUST_POSIX_TIMER_CLOCK_TRACE_QUEUE_SEND),
			0);

	timer->it_interval = 0;
	timer->it_status = RUST_POSIX_TIMER_CLOCK_ARMED;
	rust_posix_timer_clock_state_test_reset();
	posix_timer_clock_state_test_set_active_timer(timer);
	spin_lock_irqsave(&timer->it_lock, flags);
	posix_timer_queue_signal(timer);
	spin_unlock_irqrestore(&timer->it_lock, flags);
	KUNIT_EXPECT_EQ(test, RUST_POSIX_TIMER_CLOCK_DISARMED,
			timer->it_status);

	timer->it_interval = 50 * PT_MS;
	timer->it_status = RUST_POSIX_TIMER_CLOCK_ARMED;
	rust_posix_timer_clock_state_test_reset();
	posix_timer_clock_state_test_set_active_timer(timer);
	ret = posix_timer_fn(&timer->it.real.timer);
	KUNIT_EXPECT_EQ(test, HRTIMER_NORESTART, ret);
	KUNIT_EXPECT_EQ(test, RUST_POSIX_TIMER_CLOCK_REQUEUE_PENDING,
			timer->it_status);
	KUNIT_EXPECT_GE(
		test, rust_posix_timer_clock_state_test_critical_locked(), 1U);
	pt_expect_trace_order(test, RUST_POSIX_TIMER_CLOCK_TRACE_LOCK_ACQUIRE,
			      RUST_POSIX_TIMER_CLOCK_TRACE_QUEUE_CHECK);
	pt_expect_trace_order(test, RUST_POSIX_TIMER_CLOCK_TRACE_QUEUE_SEND,
			      RUST_POSIX_TIMER_CLOCK_TRACE_LOCK_RELEASE);
}

static void pt_test_native_delivery(struct kunit *test)
{
	struct kernel_siginfo info;
	struct k_itimer *timer, *outer;
	unsigned long flags;
	int ret;

	memset(&info, 0, sizeof(info));
	timer = pt_alloc_timer(test, CLOCK_REALTIME, 50 * PT_MS, SIGEV_SIGNAL);
	posix_timer_clock_state_test_set_valid(timer, true);
	timer->it_status = RUST_POSIX_TIMER_CLOCK_REQUEUE_PENDING;
	timer->it_signal_seq = 4;
	timer->it_sigqueue_seq = 4;
	timer->it_overrun = 7;
	timer->it_overrun_last = 0;
	ret = kunit_add_action_or_reset(test, pt_reset_targets, NULL);
	KUNIT_ASSERT_EQ(test, 0, ret);
	rust_posix_timer_clock_state_test_reset();
	posix_timer_clock_state_test_set_active_timer(timer);

	KUNIT_EXPECT_TRUE(test, __posixtimer_deliver_signal(&info, timer));
	KUNIT_EXPECT_EQ(test, 7, timer->it_overrun_last);
	KUNIT_EXPECT_EQ(test, -1, timer->it_overrun);
	KUNIT_EXPECT_EQ(test, 5, timer->it_signal_seq);
	KUNIT_EXPECT_EQ(test, 7, info.si_overrun);
	KUNIT_EXPECT_EQ(test, RUST_POSIX_TIMER_CLOCK_ARMED, timer->it_status);
	KUNIT_EXPECT_FALSE(test,
			   posix_timer_clock_state_test_lock_is_locked(timer));
	pt_expect_trace_order(test, RUST_POSIX_TIMER_CLOCK_TRACE_LOCK_ACQUIRE,
			      RUST_POSIX_TIMER_CLOCK_TRACE_DELIVER_REARM);
	pt_expect_trace_order(test, RUST_POSIX_TIMER_CLOCK_TRACE_DELIVER_REARM,
			      RUST_POSIX_TIMER_CLOCK_TRACE_DELIVER_PUBLISH);
	pt_expect_trace_order(test,
			      RUST_POSIX_TIMER_CLOCK_TRACE_DELIVER_PUBLISH,
			      RUST_POSIX_TIMER_CLOCK_TRACE_LOCK_RELEASE);

	timer->it_signal_seq = 8;
	timer->it_sigqueue_seq = 7;
	KUNIT_EXPECT_FALSE(test, __posixtimer_deliver_signal(&info, timer));
	KUNIT_EXPECT_EQ(test, 8, timer->it_signal_seq);

	outer = pt_alloc_timer(test, CLOCK_REALTIME, 50 * PT_MS, SIGEV_SIGNAL);
	posix_timer_clock_state_test_set_valid(outer, true);
	outer->it_signal_seq = 2;
	outer->it_sigqueue_seq = 1;
	rust_posix_timer_clock_state_test_reset();
	posix_timer_clock_state_test_set_active_timer(outer);
	spin_lock_irqsave(&current->sighand->siglock, flags);
	KUNIT_EXPECT_FALSE(test,
			   posixtimer_deliver_signal(&info, &outer->sigq));
	KUNIT_EXPECT_TRUE(test, spin_is_locked(&current->sighand->siglock));
	spin_unlock_irqrestore(&current->sighand->siglock, flags);
	KUNIT_EXPECT_FALSE(test,
			   posix_timer_clock_state_test_lock_is_locked(outer));
}

static void pt_invoke_failed_entry(struct kunit *test, u32 entry,
				   struct k_itimer *timer)
{
	struct itimerspec64 setting = {};
	struct itimerspec64 output = {};
	struct kernel_siginfo info = {};
	unsigned long flags;
	int ret;

	pt_future_setting(&setting, 100 * PT_MS, 20 * PT_MS);
	switch (entry) {
	case RUST_POSIX_TIMER_CLOCK_ENTRY_SELECT:
		KUNIT_EXPECT_NULL(test, posix_timer_clock_state_test_select(
						CLOCK_REALTIME));
		break;
	case RUST_POSIX_TIMER_CLOCK_ENTRY_CREATE:
		KUNIT_EXPECT_EQ(test, -EIO, common_timer_create(timer));
		break;
	case RUST_POSIX_TIMER_CLOCK_ENTRY_EXPIRE:
		KUNIT_EXPECT_EQ(test, HRTIMER_NORESTART,
				posix_timer_fn(&timer->it.real.timer));
		break;
	case RUST_POSIX_TIMER_CLOCK_ENTRY_QUEUE:
		spin_lock_irqsave(&timer->it_lock, flags);
		posix_timer_queue_signal(timer);
		spin_unlock_irqrestore(&timer->it_lock, flags);
		break;
	case RUST_POSIX_TIMER_CLOCK_ENTRY_DELIVER_INNER:
		KUNIT_EXPECT_FALSE(test,
				   __posixtimer_deliver_signal(&info, timer));
		break;
	case RUST_POSIX_TIMER_CLOCK_ENTRY_DELIVER_OUTER:
		spin_lock_irqsave(&current->sighand->siglock, flags);
		KUNIT_EXPECT_FALSE(
			test, posixtimer_deliver_signal(&info, &timer->sigq));
		spin_unlock_irqrestore(&current->sighand->siglock, flags);
		break;
	case RUST_POSIX_TIMER_CLOCK_ENTRY_REARM:
		KUNIT_EXPECT_FALSE(test, common_hrtimer_rearm(timer));
		break;
	case RUST_POSIX_TIMER_CLOCK_ENTRY_REMAINING:
		KUNIT_EXPECT_EQ(test, 0, common_hrtimer_remaining(timer, 0));
		break;
	case RUST_POSIX_TIMER_CLOCK_ENTRY_FORWARD:
		KUNIT_EXPECT_EQ(test, 0, common_hrtimer_forward(timer, 0));
		break;
	case RUST_POSIX_TIMER_CLOCK_ENTRY_GET:
		common_timer_get(timer, &output);
		KUNIT_EXPECT_EQ(test, 0, output.it_value.tv_sec);
		break;
	case RUST_POSIX_TIMER_CLOCK_ENTRY_ARM:
		KUNIT_EXPECT_FALSE(test,
				   common_hrtimer_arm(timer, 1, false, false));
		break;
	case RUST_POSIX_TIMER_CLOCK_ENTRY_TRY_CANCEL:
		KUNIT_EXPECT_EQ(test, 0, common_hrtimer_try_to_cancel(timer));
		break;
	case RUST_POSIX_TIMER_CLOCK_ENTRY_WAIT_HRTIMER:
		common_timer_wait_running(timer);
		break;
	case RUST_POSIX_TIMER_CLOCK_ENTRY_WAIT_CLOCK:
		timer_wait_running(timer);
		break;
	case RUST_POSIX_TIMER_CLOCK_ENTRY_SET_COMMON:
		posix_timer_set_common(timer, &setting);
		KUNIT_EXPECT_EQ(test, 0, timer->it_interval);
		break;
	case RUST_POSIX_TIMER_CLOCK_ENTRY_SET:
		spin_lock_irqsave(&timer->it_lock, flags);
		ret = common_timer_set(timer, 0, &setting, NULL);
		spin_unlock_irqrestore(&timer->it_lock, flags);
		KUNIT_EXPECT_EQ(test, RUST_POSIX_TIMER_CLOCK_TIMER_RETRY, ret);
		KUNIT_EXPECT_EQ(test, 0, timer->it_interval);
		break;
	case RUST_POSIX_TIMER_CLOCK_ENTRY_DELETE:
		spin_lock_irqsave(&timer->it_lock, flags);
		ret = common_timer_del(timer);
		spin_unlock_irqrestore(&timer->it_lock, flags);
		KUNIT_EXPECT_EQ(test, RUST_POSIX_TIMER_CLOCK_TIMER_RETRY, ret);
		KUNIT_EXPECT_EQ(test, RUST_POSIX_TIMER_CLOCK_DISARMED,
				timer->it_status);
		break;
	default:
		KUNIT_FAIL(test, "unknown POSIX timer clock entry");
	}
}

static void pt_test_native_failure_entries(struct kunit *test)
{
	struct k_itimer *timer;
	u32 entry;
	int ret;

	timer = pt_alloc_timer(test, CLOCK_REALTIME, 0, SIGEV_SIGNAL);
	ret = kunit_add_action_or_reset(test, pt_reset_targets, NULL);
	KUNIT_ASSERT_EQ(test, 0, ret);
	rust_posix_timer_clock_state_test_reset();
	posix_timer_clock_state_test_set_active_timer(timer);

	for (entry = RUST_POSIX_TIMER_CLOCK_ENTRY_SELECT;
	     entry <= RUST_POSIX_TIMER_CLOCK_ENTRY_COUNT; entry++) {
		rust_posix_timer_clock_state_test_fail_next(
			entry, RUST_POSIX_TIMER_CLOCK_STAGE_ENTRY);
		pt_invoke_failed_entry(test, entry, timer);
		KUNIT_EXPECT_EQ(test, entry,
				rust_posix_timer_clock_state_test_failures());
		KUNIT_EXPECT_GT(test,
				rust_posix_timer_clock_state_test_count(
					entry,
					RUST_POSIX_TIMER_CLOCK_STAGE_ROLLBACK),
				0U);
		KUNIT_EXPECT_EQ(test, 0U,
				rust_posix_timer_clock_state_test_count(
					entry,
					RUST_POSIX_TIMER_CLOCK_STAGE_COMPLETE));
		KUNIT_EXPECT_TRUE(
			test, rust_posix_timer_clock_state_test_state_clear());
	}

	KUNIT_EXPECT_TRUE(test,
			  rust_posix_timer_clock_state_test_observe_all());
}

static void pt_test_native_progress_rollback(struct kunit *test)
{
	struct itimerspec64 setting;
	struct k_itimer *timer;
	unsigned long flags;
	int ret;

	timer = pt_alloc_timer(test, CLOCK_REALTIME, 0, SIGEV_SIGNAL);
	ret = kunit_add_action_or_reset(test, pt_reset_targets, NULL);
	KUNIT_ASSERT_EQ(test, 0, ret);
	rust_posix_timer_clock_state_test_reset();
	posix_timer_clock_state_test_set_active_timer(timer);
	timer->it_overrun = 17;
	timer->it_overrun_last = 19;
	pt_future_setting(&setting, 100 * PT_MS, 20 * PT_MS);
	rust_posix_timer_clock_state_test_fail_next(
		RUST_POSIX_TIMER_CLOCK_ENTRY_SET,
		RUST_POSIX_TIMER_CLOCK_STAGE_PROGRESS);

	spin_lock_irqsave(&timer->it_lock, flags);
	ret = common_timer_set(timer, 0, &setting, NULL);
	spin_unlock_irqrestore(&timer->it_lock, flags);
	KUNIT_EXPECT_EQ(test, RUST_POSIX_TIMER_CLOCK_TIMER_RETRY, ret);
	KUNIT_EXPECT_EQ(test, 0, timer->it_interval);
	KUNIT_EXPECT_EQ(test, 17, timer->it_overrun);
	KUNIT_EXPECT_EQ(test, 19, timer->it_overrun_last);
	KUNIT_EXPECT_EQ(test, RUST_POSIX_TIMER_CLOCK_DISARMED,
			timer->it_status);
	KUNIT_EXPECT_EQ(test, 1U, rust_posix_timer_clock_state_test_failures());
	KUNIT_EXPECT_GT(test,
			rust_posix_timer_clock_state_test_count(
				RUST_POSIX_TIMER_CLOCK_ENTRY_SET,
				RUST_POSIX_TIMER_CLOCK_STAGE_ROLLBACK),
			0U);
	KUNIT_EXPECT_EQ(test, 0U,
			rust_posix_timer_clock_state_test_count(
				RUST_POSIX_TIMER_CLOCK_ENTRY_SET,
				RUST_POSIX_TIMER_CLOCK_STAGE_COMPLETE));
	KUNIT_EXPECT_TRUE(test,
			  rust_posix_timer_clock_state_test_state_clear());
}

static void pt_test_native_trace_order(struct kunit *test)
{
	struct k_itimer *timer;
	int ret;

	timer = pt_alloc_timer(test, CLOCK_REALTIME, 50 * PT_MS, SIGEV_SIGNAL);
	posix_timer_clock_state_test_set_valid(timer, true);
	timer->it_status = RUST_POSIX_TIMER_CLOCK_ARMED;
	ret = kunit_add_action_or_reset(test, pt_reset_targets, NULL);
	KUNIT_ASSERT_EQ(test, 0, ret);
	rust_posix_timer_clock_state_test_reset();
	posix_timer_clock_state_test_set_active_timer(timer);

	KUNIT_EXPECT_EQ(test, HRTIMER_NORESTART,
			posix_timer_fn(&timer->it.real.timer));
	pt_expect_trace_order(test, RUST_POSIX_TIMER_CLOCK_TRACE_LOCK_ACQUIRE,
			      RUST_POSIX_TIMER_CLOCK_TRACE_QUEUE_CHECK);
	pt_expect_trace_order(test, RUST_POSIX_TIMER_CLOCK_TRACE_QUEUE_CHECK,
			      RUST_POSIX_TIMER_CLOCK_TRACE_QUEUE_STATUS);
	pt_expect_trace_order(test, RUST_POSIX_TIMER_CLOCK_TRACE_QUEUE_STATUS,
			      RUST_POSIX_TIMER_CLOCK_TRACE_QUEUE_SEND);
	pt_expect_trace_order(test, RUST_POSIX_TIMER_CLOCK_TRACE_QUEUE_SEND,
			      RUST_POSIX_TIMER_CLOCK_TRACE_LOCK_RELEASE);
	pt_expect_trace_order(test, RUST_POSIX_TIMER_CLOCK_TRACE_LOCK_RELEASE,
			      RUST_POSIX_TIMER_CLOCK_TRACE_COMPLETE);
	KUNIT_EXPECT_GE(
		test, rust_posix_timer_clock_state_test_critical_locked(), 1U);
}

#endif /* CONFIG_RUST_POSIX_TIMER_CLOCK_STATE */

static struct kunit_case posix_timer_clock_state_test_cases[] = {
	KUNIT_CASE(pt_test_clock_selection),
	KUNIT_CASE(pt_test_common_set_get_del),
	KUNIT_CASE(pt_test_queue_invalid),
	KUNIT_CASE(pt_test_concurrent_replacement),
#ifdef CONFIG_RUST_POSIX_TIMER_CLOCK_STATE
	KUNIT_CASE(pt_test_native_create_and_migration),
	KUNIT_CASE(pt_test_native_forward_and_rearm),
	KUNIT_CASE(pt_test_native_queue_and_expiry),
	KUNIT_CASE(pt_test_native_delivery),
	KUNIT_CASE(pt_test_native_failure_entries),
	KUNIT_CASE(pt_test_native_progress_rollback),
	KUNIT_CASE(pt_test_native_trace_order),
#endif
	{}
};

static struct kunit_suite posix_timer_clock_state_test_suite = {
	.name = "posix-timer-clock-state",
	.test_cases = posix_timer_clock_state_test_cases,
};

kunit_test_suite(posix_timer_clock_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for POSIX timer clock state");
MODULE_LICENSE("GPL");
