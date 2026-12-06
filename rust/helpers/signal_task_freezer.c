// SPDX-License-Identifier: GPL-2.0

#include <asm/barrier.h>
#include <linux/sched.h>
#include <linux/sched/signal.h>

__rust_helper void rust_helper_signal_task_freezer_clear_notify(void)
{
	clear_thread_flag(TIF_NOTIFY_SIGNAL);
}

__rust_helper void rust_helper_signal_task_freezer_after_atomic(void)
{
	/* Order notify-signal clearing before subsequent scheduler checks. */
	smp_mb__after_atomic();
}

__rust_helper bool
rust_helper_signal_task_freezer_test_and_set_notify(struct task_struct *task)
{
	return test_and_set_tsk_thread_flag(task, TIF_NOTIFY_SIGNAL);
}

__rust_helper bool
rust_helper_signal_task_freezer_wake_interruptible(struct task_struct *task)
{
	return wake_up_state(task, TASK_INTERRUPTIBLE);
}

__rust_helper void
rust_helper_signal_task_freezer_kick(struct task_struct *task)
{
	kick_process(task);
}

__rust_helper bool
rust_helper_signal_task_freezer_test_sigpending(struct task_struct *task)
{
	return test_tsk_thread_flag(task, TIF_SIGPENDING);
}

__rust_helper bool
rust_helper_signal_task_freezer_test_notify_signal(struct task_struct *task)
{
	return test_tsk_thread_flag(task, TIF_NOTIFY_SIGNAL);
}

__rust_helper unsigned int
rust_helper_signal_task_freezer_read_flags(struct task_struct *task)
{
	return READ_ONCE(task->flags);
}
