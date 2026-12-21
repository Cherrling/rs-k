// SPDX-License-Identifier: GPL-2.0

#include <linux/sched.h>
#include <linux/sched/jobctl.h>
#include <linux/sched/signal.h>
#include <linux/seccomp.h>
#include <linux/signal-control-state-rust.h>
#include <linux/signal.h>
#include <linux/types.h>

__rust_helper void rust_helper_signal_control_check_set_mask(unsigned long mask)
{
	BUG_ON(mask & ~(JOBCTL_PENDING_MASK | JOBCTL_STOP_CONSUME |
			JOBCTL_STOP_SIGMASK | JOBCTL_TRAPPING));
	BUG_ON((mask & JOBCTL_TRAPPING) && !(mask & JOBCTL_PENDING_MASK));
}

__rust_helper void
rust_helper_signal_control_check_clear_mask(unsigned long mask)
{
	BUG_ON(mask & ~JOBCTL_PENDING_MASK);
}

__rust_helper void rust_helper_signal_control_mb(void)
{
	smp_mb(); /* advised by wake_up_bit() */
}

__rust_helper void
rust_helper_signal_control_wake_jobctl_trapping(struct task_struct *task)
{
	wake_up_bit(&task->jobctl, JOBCTL_TRAPPING_BIT);
}

__rust_helper void rust_helper_signal_control_warn_once(bool condition)
{
	WARN_ON_ONCE(condition);
}

__rust_helper void
rust_helper_signal_control_set_stop_flags(struct signal_struct *signal,
					  unsigned int flags)
{
	signal_set_stop_flags(signal, flags);
}

__rust_helper void rust_helper_signal_control_lock_current_sighand(void)
{
	spin_lock_irq(&current->sighand->siglock);
}

__rust_helper void rust_helper_signal_control_unlock_current_sighand(void)
{
	spin_unlock_irq(&current->sighand->siglock);
}

__rust_helper unsigned long
rust_helper_signal_control_lock_sighand(struct task_struct *task)
{
	unsigned long flags;

	spin_lock_irqsave(&task->sighand->siglock, flags);

	return flags;
}

__rust_helper void
rust_helper_signal_control_unlock_sighand(struct task_struct *task,
					  unsigned long flags)
{
	spin_unlock_irqrestore(&task->sighand->siglock, flags);
}

__rust_helper void
rust_helper_signal_control_unlock_task_sighand(struct task_struct *task,
					       unsigned long flags)
{
	unlock_task_sighand(task, &flags);
}

__rust_helper void
rust_helper_signal_control_clear_sigpending_flag(struct task_struct *task)
{
	clear_tsk_thread_flag(task, TIF_SIGPENDING);
}

__rust_helper bool rust_helper_signal_control_sig_kernel_only(int sig)
{
	return sig_kernel_only(sig);
}

__rust_helper bool
rust_helper_signal_control_handler_is_ign(__sighandler_t handler)
{
	return handler == SIG_IGN;
}

__rust_helper __sighandler_t rust_helper_signal_control_sig_ign(void)
{
	return SIG_IGN;
}

__rust_helper __sighandler_t rust_helper_signal_control_sig_dfl(void)
{
	return SIG_DFL;
}

__rust_helper void rust_helper_signal_control_sig_empty(sigset_t *set)
{
	sigemptyset(set);
}

__rust_helper void rust_helper_signal_control_sig_add(sigset_t *set, int sig)
{
	sigaddset(set, sig);
}

__rust_helper void
rust_helper_signal_control_sig_remove_unblockable(sigset_t *set)
{
	sigdelset(set, SIGKILL);
	sigdelset(set, SIGSTOP);
}

__rust_helper bool rust_helper_signal_control_sig_equal(const sigset_t *left,
							const sigset_t *right)
{
	return sigequalsets(left, right);
}

__rust_helper void rust_helper_signal_control_sig_or(sigset_t *dest,
						     const sigset_t *left,
						     const sigset_t *right)
{
	sigorsets(dest, left, right);
}

__rust_helper void rust_helper_signal_control_sig_andnot(sigset_t *dest,
							 const sigset_t *left,
							 const sigset_t *right)
{
	sigandnsets(dest, left, right);
}

__rust_helper void
rust_helper_signal_control_clear_action_restorer(struct k_sigaction *action)
{
#ifdef __ARCH_HAS_SA_RESTORER
	action->sa.sa_restorer = NULL;
#else
	(void)action;
#endif
}

__rust_helper struct task_struct *
rust_helper_signal_control_first_thread(struct signal_struct *signal)
{
	struct task_struct *task;

	__for_each_thread(signal, task)
		return task;

	return NULL;
}

__rust_helper struct task_struct *
rust_helper_signal_control_next_thread(struct task_struct *task)
{
	if (list_is_last(&task->thread_node, &task->signal->thread_head))
		return NULL;

	return list_next_entry(task, thread_node);
}

__rust_helper bool
rust_helper_signal_control_thread_group_empty(struct task_struct *task)
{
	return thread_group_empty(task);
}

__rust_helper unsigned int rust_helper_signal_control_seccomp_mode(void)
{
	return seccomp_mode(&current->seccomp);
}

__rust_helper void
rust_helper_signal_control_copy_siginfo(kernel_siginfo_t *dest,
					const kernel_siginfo_t *source)
{
	copy_siginfo(dest, source);
}
