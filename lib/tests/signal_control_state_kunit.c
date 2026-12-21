// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/ptrace.h>
#include <linux/sched.h>
#include <linux/sched/jobctl.h>
#include <linux/sched/signal.h>
#include <linux/signal-control-state-rust.h>
#include <linux/signal.h>
#include <linux/smp.h>

#define SIGNAL_CONTROL_WORKERS 4
#define SIGNAL_CONTROL_REPEATS 3

struct signal_control_worker {
	struct completion started;
	atomic_t loops;
	atomic_t errors;
};

static void signal_control_test_handler(int sig)
{
	/* The installed handler marker never executes in these tests. */
	(void)sig;
}

static void signal_control_lock(struct task_struct *task, unsigned long *flags)
{
	spin_lock_irqsave(&task->sighand->siglock, *flags);
}

static void signal_control_unlock(struct task_struct *task, unsigned long flags)
{
	spin_unlock_irqrestore(&task->sighand->siglock, flags);
}

static void signal_control_fill_action(struct k_sigaction *action,
				       __sighandler_t handler)
{
	memset(action, 0, sizeof(*action));
	action->sa.sa_handler = handler;
	action->sa.sa_flags = SA_RESTART | (1UL << 29);
	sigemptyset(&action->sa.sa_mask);
	sigaddset(&action->sa.sa_mask, SIGKILL);
	sigaddset(&action->sa.sa_mask, SIGSTOP);
}

static int signal_control_worker_fn(void *data)
{
	struct signal_control_worker *worker = data;
	struct k_sigaction installed;
	struct k_sigaction saved;
	sigset_t saved_blocked;
	sigset_t one;
	unsigned long jobctl;
	unsigned long ptrace;
	unsigned long flags;
	int round;
	int ret;

	saved = current->sighand->action[SIGUSR1 - 1];
	saved_blocked = current->blocked;
	jobctl = current->jobctl;
	ptrace = current->ptrace;

	for (round = 0; round < SIGNAL_CONTROL_REPEATS; round++) {
		signal_control_fill_action(&installed,
					   signal_control_test_handler);
		ret = do_sigaction(SIGUSR1, &installed, NULL);
		if (ret)
			atomic_inc(&worker->errors);
		if (current->sighand->action[SIGUSR1 - 1].sa.sa_handler !=
		    signal_control_test_handler)
			atomic_inc(&worker->errors);
		ret = do_sigaction(SIGUSR1, &saved, NULL);
		if (ret)
			atomic_inc(&worker->errors);

		sigemptyset(&one);
		sigaddset(&one, SIGUSR1);
		ret = sigprocmask(SIG_BLOCK, &one, NULL);
		if (ret || !sigismember(&current->blocked, SIGUSR1))
			atomic_inc(&worker->errors);
		ret = sigprocmask(SIG_UNBLOCK, &one, NULL);
		if (ret || !sigequalsets(&current->blocked, &saved_blocked))
			atomic_inc(&worker->errors);

		signal_control_lock(current, &flags);
		if (!task_set_jobctl_pending(current, JOBCTL_TRAP_STOP))
			atomic_inc(&worker->errors);
		task_clear_jobctl_pending(current, JOBCTL_TRAP_STOP);
		if (current->jobctl & JOBCTL_TRAP_MASK)
			atomic_inc(&worker->errors);
		signal_control_unlock(current, flags);

		signal_control_lock(current, &flags);
		sigaddset(&current->pending.signal, SIGUSR1);
		sigaddset(&current->signal->shared_pending.signal, SIGUSR1);
		signal_control_unlock(current, flags);
		flush_signals(current);
		if (!sigisemptyset(&current->pending.signal) ||
		    !sigisemptyset(&current->signal->shared_pending.signal))
			atomic_inc(&worker->errors);

		ret = ptrace_setoptions(current, PTRACE_O_TRACESYSGOOD);
		if (ret ||
		    (current->ptrace & (PTRACE_O_MASK << PT_OPT_FLAG_SHIFT)) !=
			    (PTRACE_O_TRACESYSGOOD << PT_OPT_FLAG_SHIFT))
			atomic_inc(&worker->errors);
		ret = ptrace_setoptions(current, 0);
		if (ret ||
		    (current->ptrace & (PTRACE_O_MASK << PT_OPT_FLAG_SHIFT)))
			atomic_inc(&worker->errors);

		atomic_inc(&worker->loops);
		cond_resched();
	}

	current->ptrace = ptrace;
	if (!sigequalsets(&current->blocked, &saved_blocked)) {
		ret = sigprocmask(SIG_SETMASK, &saved_blocked, NULL);
		if (ret)
			atomic_inc(&worker->errors);
	}
	signal_control_lock(current, &flags);
	current->jobctl = jobctl;
	signal_control_unlock(current, flags);
	complete(&worker->started);
	while (!kthread_should_stop())
		cond_resched();
	return 0;
}

static void signal_control_state_actions_and_masks(struct kunit *test)
{
	struct k_sigaction installed;
	struct k_sigaction saved;
	struct k_sigaction returned;
	sigset_t saved_blocked;
	sigset_t mask;
	sigset_t old;
	unsigned long flags;
	int ret;

	saved = current->sighand->action[SIGUSR1 - 1];
	saved_blocked = current->blocked;

	signal_control_fill_action(&installed, signal_control_test_handler);
	ret = do_sigaction(SIGUSR1, &installed, &returned);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, (unsigned long)saved.sa.sa_handler,
			(unsigned long)returned.sa.sa_handler);
	KUNIT_EXPECT_EQ(test, 0, (long)returned.sa.sa_flags);
	KUNIT_EXPECT_EQ(
		test, SA_RESTART,
		(long)current->sighand->action[SIGUSR1 - 1].sa.sa_flags);
	KUNIT_EXPECT_EQ(test, (unsigned long)signal_control_test_handler,
			(unsigned long)current->sighand->action[SIGUSR1 - 1]
				.sa.sa_handler);
	KUNIT_EXPECT_FALSE(
		test,
		sigismember(&current->sighand->action[SIGUSR1 - 1].sa.sa_mask,
			    SIGKILL));
	KUNIT_EXPECT_FALSE(
		test,
		sigismember(&current->sighand->action[SIGUSR1 - 1].sa.sa_mask,
			    SIGSTOP));
	KUNIT_EXPECT_EQ(test, -EINVAL, do_sigaction(SIGKILL, &installed, NULL));

	ret = do_sigaction(SIGUSR1, &saved, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, (unsigned long)saved.sa.sa_handler,
			(unsigned long)current->sighand->action[SIGUSR1 - 1]
				.sa.sa_handler);

	kernel_sigaction(SIGUSR1, SIG_IGN);
	KUNIT_EXPECT_EQ(test, (unsigned long)SIG_IGN,
			(unsigned long)current->sighand->action[SIGUSR1 - 1]
				.sa.sa_handler);
	kernel_sigaction(SIGUSR1, saved.sa.sa_handler);

	sigemptyset(&mask);
	sigaddset(&mask, SIGUSR1);
	KUNIT_EXPECT_EQ(test, 0, sigprocmask(SIG_BLOCK, &mask, &old));
	KUNIT_EXPECT_TRUE(test, sigequalsets(&old, &saved_blocked));
	KUNIT_EXPECT_TRUE(test, sigismember(&current->blocked, SIGUSR1));
	KUNIT_EXPECT_EQ(test, 0, sigprocmask(SIG_UNBLOCK, &mask, NULL));
	KUNIT_EXPECT_TRUE(test,
			  sigequalsets(&current->blocked, &saved_blocked));
	KUNIT_EXPECT_EQ(test, -EINVAL, sigprocmask(-1, &mask, NULL));

	sigemptyset(&mask);
	sigaddset(&mask, SIGKILL);
	sigaddset(&mask, SIGSTOP);
	sigaddset(&mask, SIGUSR2);
	set_current_blocked(&mask);
	KUNIT_EXPECT_FALSE(test, sigismember(&current->blocked, SIGKILL));
	KUNIT_EXPECT_FALSE(test, sigismember(&current->blocked, SIGSTOP));
	KUNIT_EXPECT_TRUE(test, sigismember(&current->blocked, SIGUSR2));

	KUNIT_EXPECT_EQ(test, 0,
			sigprocmask(SIG_SETMASK, &saved_blocked, NULL));
	KUNIT_EXPECT_TRUE(test,
			  sigequalsets(&current->blocked, &saved_blocked));

	signal_control_lock(current, &flags);
	__set_task_blocked(current, &mask);
	signal_control_unlock(current, flags);
	KUNIT_EXPECT_FALSE(test, sigismember(&current->blocked, SIGKILL));
	KUNIT_EXPECT_FALSE(test, sigismember(&current->blocked, SIGSTOP));
	KUNIT_EXPECT_TRUE(test, sigismember(&current->blocked, SIGUSR2));
	__set_current_blocked(&saved_blocked);
	KUNIT_EXPECT_TRUE(test,
			  sigequalsets(&current->blocked, &saved_blocked));
}

static void signal_control_state_handlers_and_pending(struct kunit *test)
{
	struct k_sigaction ignored;
	struct k_sigaction custom;
	unsigned long flags;
	int index;

	signal_control_fill_action(&custom, signal_control_test_handler);
	signal_control_fill_action(&ignored, SIG_IGN);
	KUNIT_EXPECT_EQ(test, 0, do_sigaction(SIGUSR1, &ignored, NULL));
	KUNIT_EXPECT_EQ(test, 0, do_sigaction(SIGUSR2, &custom, NULL));

	signal_control_lock(current, &flags);
	sigaddset(&current->pending.signal, SIGUSR1);
	sigaddset(&current->signal->shared_pending.signal, SIGUSR1);
	signal_control_unlock(current, flags);
	flush_signals(current);
	KUNIT_EXPECT_TRUE(test, sigisemptyset(&current->pending.signal));
	KUNIT_EXPECT_TRUE(
		test, sigisemptyset(&current->signal->shared_pending.signal));

	flush_signal_handlers(current, 0);
	KUNIT_EXPECT_EQ(test, (unsigned long)SIG_IGN,
			(unsigned long)current->sighand->action[SIGUSR1 - 1]
				.sa.sa_handler);
	KUNIT_EXPECT_EQ(test, (unsigned long)SIG_DFL,
			(unsigned long)current->sighand->action[SIGUSR2 - 1]
				.sa.sa_handler);
	KUNIT_EXPECT_EQ(
		test, 0,
		(long)current->sighand->action[SIGUSR2 - 1].sa.sa_flags);
	KUNIT_EXPECT_TRUE(
		test,
		sigisemptyset(
			&current->sighand->action[SIGUSR2 - 1].sa.sa_mask));

	flush_signal_handlers(current, 1);
	KUNIT_EXPECT_EQ(test, (unsigned long)SIG_DFL,
			(unsigned long)current->sighand->action[SIGUSR1 - 1]
				.sa.sa_handler);

	ignore_signals(current);
	for (index = 0; index < _NSIG; index++)
		KUNIT_EXPECT_EQ(test, (unsigned long)SIG_IGN,
				(unsigned long)current->sighand->action[index]
					.sa.sa_handler);
	KUNIT_EXPECT_TRUE(test, sigisemptyset(&current->pending.signal));
	KUNIT_EXPECT_TRUE(
		test, sigisemptyset(&current->signal->shared_pending.signal));
}

static void signal_control_state_jobctl_and_group_stop(struct kunit *test)
{
	unsigned long saved_jobctl = current->jobctl;
	unsigned long flags;
	int saved_count = current->signal->group_stop_count;
	unsigned int saved_flags = current->signal->flags;
	unsigned long trapping;
	unsigned long pending;
	bool first_set;
	bool second_set;
	bool stop_done;
	bool stopped_already_done;
	bool no_consume_done;
	int count_after_join;
	unsigned long join_bits;
	int count_after_stop;
	unsigned long stopped_flags;

	signal_control_lock(current, &flags);
	current->jobctl = 0;
	current->signal->group_stop_count = 0;
	current->signal->flags &= ~SIGNAL_STOP_STOPPED;
	first_set = task_set_jobctl_pending(
		current, SIGSTOP | JOBCTL_STOP_PENDING | JOBCTL_STOP_CONSUME);
	current->jobctl = 0;
	second_set = task_set_jobctl_pending(current, JOBCTL_TRAP_STOP |
							      JOBCTL_TRAPPING);
	task_clear_jobctl_pending(current, JOBCTL_TRAP_STOP);
	trapping = current->jobctl & JOBCTL_TRAPPING;
	task_set_jobctl_pending(current, SIGTSTP | JOBCTL_STOP_PENDING |
						 JOBCTL_TRAPPING);
	task_clear_jobctl_pending(current, JOBCTL_STOP_PENDING);
	pending = current->jobctl & JOBCTL_PENDING_MASK;
	task_clear_jobctl_trapping(current);

	current->jobctl = SIGTSTP;
	current->signal->group_stop_count = 2;
	task_join_group_stop(current);
	count_after_join = current->signal->group_stop_count;
	join_bits = current->jobctl &
		    (JOBCTL_STOP_PENDING | JOBCTL_STOP_CONSUME);

	current->jobctl = JOBCTL_STOP_PENDING | JOBCTL_STOP_CONSUME;
	current->signal->group_stop_count = 1;
	stop_done = task_participate_group_stop(current);
	count_after_stop = current->signal->group_stop_count;
	stopped_flags = current->signal->flags & SIGNAL_STOP_STOPPED;

	current->jobctl = JOBCTL_STOP_PENDING | JOBCTL_STOP_CONSUME;
	current->signal->group_stop_count = 1;
	stopped_already_done = task_participate_group_stop(current);

	current->jobctl = JOBCTL_STOP_PENDING;
	current->signal->group_stop_count = 1;
	no_consume_done = task_participate_group_stop(current);
	signal_control_unlock(current, flags);

	KUNIT_EXPECT_TRUE(test, first_set);
	KUNIT_EXPECT_TRUE(test, second_set);
	KUNIT_EXPECT_EQ(test, 0UL, trapping);
	KUNIT_EXPECT_EQ(test, 0UL, pending);
	KUNIT_EXPECT_EQ(test, 3, count_after_join);
	KUNIT_EXPECT_EQ(test, JOBCTL_STOP_PENDING | JOBCTL_STOP_CONSUME,
			join_bits);
	KUNIT_EXPECT_TRUE(test, stop_done);
	KUNIT_EXPECT_EQ(test, 0, count_after_stop);
	KUNIT_EXPECT_NE(test, 0UL, stopped_flags);
	KUNIT_EXPECT_FALSE(test, stopped_already_done);
	KUNIT_EXPECT_FALSE(test, no_consume_done);
	KUNIT_EXPECT_EQ(test, 1, current->signal->group_stop_count);

	signal_control_lock(current, &flags);
	current->jobctl = saved_jobctl;
	current->signal->group_stop_count = saved_count;
	current->signal->flags = saved_flags;
	signal_control_unlock(current, flags);
}

static void signal_control_state_ptrace_control(struct kunit *test)
{
	kernel_siginfo_t source;
	kernel_siginfo_t result;
	kernel_siginfo_t target;
	unsigned long saved_ptrace = current->ptrace;
	kernel_siginfo_t *saved_last = current->last_siginfo;
	unsigned long flags;
	unsigned long options;

	KUNIT_EXPECT_EQ(test, 0, check_ptrace_options(0));
	KUNIT_EXPECT_EQ(test, 0, check_ptrace_options(PTRACE_O_TRACESYSGOOD));
	KUNIT_EXPECT_EQ(test, -EINVAL, check_ptrace_options(~(PTRACE_O_MASK)));
	KUNIT_EXPECT_EQ(test, 0,
			ptrace_setoptions(current, PTRACE_O_TRACESYSGOOD));
	options = current->ptrace & (PTRACE_O_MASK << PT_OPT_FLAG_SHIFT);
	KUNIT_EXPECT_EQ(test, PTRACE_O_TRACESYSGOOD << PT_OPT_FLAG_SHIFT,
			options);
	KUNIT_EXPECT_EQ(test, 0, ptrace_setoptions(current, 0));
	current->ptrace = saved_ptrace;

	clear_siginfo(&source);
	source.si_signo = SIGUSR2;
	source.si_errno = 7;
	source.si_code = SI_USER;
	source._sifields._kill._pid = 123;
	clear_siginfo(&target);

	signal_control_lock(current, &flags);
	current->last_siginfo = &source;
	signal_control_unlock(current, flags);
	KUNIT_EXPECT_EQ(test, 0, ptrace_getsiginfo(current, &result));
	KUNIT_EXPECT_EQ(test, source.si_signo, result.si_signo);
	KUNIT_EXPECT_EQ(test, source.si_errno, result.si_errno);
	KUNIT_EXPECT_EQ(test, source.si_code, result.si_code);
	KUNIT_EXPECT_EQ(test, 123, result._sifields._kill._pid);

	signal_control_lock(current, &flags);
	current->last_siginfo = &target;
	signal_control_unlock(current, flags);
	KUNIT_EXPECT_EQ(test, 0, ptrace_setsiginfo(current, &source));
	KUNIT_EXPECT_EQ(test, source.si_signo, target.si_signo);
	KUNIT_EXPECT_EQ(test, source.si_errno, target.si_errno);
	KUNIT_EXPECT_EQ(test, source.si_code, target.si_code);
	KUNIT_EXPECT_EQ(test, 123, target._sifields._kill._pid);

	signal_control_lock(current, &flags);
	current->last_siginfo = NULL;
	signal_control_unlock(current, flags);
	KUNIT_EXPECT_EQ(test, -EINVAL, ptrace_getsiginfo(current, &result));
	KUNIT_EXPECT_EQ(test, -EINVAL, ptrace_setsiginfo(current, &source));

	signal_control_lock(current, &flags);
	current->last_siginfo = saved_last;
	signal_control_unlock(current, flags);
}

static void signal_control_state_concurrent(struct kunit *test)
{
	struct signal_control_worker workers[SIGNAL_CONTROL_WORKERS];
	struct task_struct *tasks[SIGNAL_CONTROL_WORKERS];
	unsigned int online = num_online_cpus();
	int index;
	unsigned int cpu;

	for (index = 0; index < SIGNAL_CONTROL_WORKERS; index++) {
		init_completion(&workers[index].started);
		atomic_set(&workers[index].loops, 0);
		atomic_set(&workers[index].errors, 0);
		cpu = index % online;
		tasks[index] = kthread_create_on_cpu(signal_control_worker_fn,
						     &workers[index], cpu,
						     "signal-control-%u");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[index]);
	}

	for (index = 0; index < SIGNAL_CONTROL_WORKERS; index++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[index]));
	for (index = 0; index < SIGNAL_CONTROL_WORKERS; index++)
		wait_for_completion(&workers[index].started);
	for (index = 0; index < SIGNAL_CONTROL_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
		KUNIT_EXPECT_EQ(test, SIGNAL_CONTROL_REPEATS,
				atomic_read(&workers[index].loops));
	}
	for (index = 0; index < SIGNAL_CONTROL_WORKERS; index++)
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[index]));
}

static void signal_control_state_repeat(struct kunit *test)
{
	struct k_sigaction installed;
	struct k_sigaction saved = current->sighand->action[SIGUSR2 - 1];
	sigset_t saved_blocked = current->blocked;
	sigset_t one;
	int round;

	sigemptyset(&one);
	sigaddset(&one, SIGUSR2);
	for (round = 0; round < SIGNAL_CONTROL_REPEATS; round++) {
		signal_control_fill_action(&installed,
					   signal_control_test_handler);
		KUNIT_ASSERT_EQ(test, 0,
				do_sigaction(SIGUSR2, &installed, NULL));
		KUNIT_ASSERT_EQ(test, 0, sigprocmask(SIG_BLOCK, &one, NULL));
		KUNIT_ASSERT_TRUE(test,
				  sigismember(&current->blocked, SIGUSR2));
		KUNIT_ASSERT_EQ(test, 0, sigprocmask(SIG_UNBLOCK, &one, NULL));
		KUNIT_ASSERT_EQ(test, 0, do_sigaction(SIGUSR2, &saved, NULL));
		KUNIT_ASSERT_TRUE(test, sigequalsets(&current->blocked,
						     &saved_blocked));
	}
}

#ifdef CONFIG_RUST_SIGNAL_CONTROL_STATE
static u32 signal_control_complete_count(u32 entry)
{
	return rust_signal_control_test_count(
		entry, RUST_SIGNAL_CONTROL_TEST_STAGE_COMPLETE);
}

static void signal_control_state_direct_entries(struct kunit *test)
{
	struct k_sigaction *saved_actions;
	struct k_sigaction installed;
	sigset_t saved_blocked = current->blocked;
	sigset_t mask;
	unsigned long saved_jobctl = current->jobctl;
	unsigned long saved_ptrace = current->ptrace;
	unsigned long flags;
	kernel_siginfo_t *saved_last = current->last_siginfo;
	kernel_siginfo_t source;
	kernel_siginfo_t result;
	int saved_group_stop_count = current->signal->group_stop_count;
	unsigned int saved_signal_flags = current->signal->flags;
	u32 entry;

	rust_signal_control_test_scope(false);
	rust_signal_control_test_reset();
	rust_signal_control_test_capture(true);

	saved_actions =
		kunit_kmalloc(test, sizeof(*saved_actions) * _NSIG, GFP_KERNEL);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, saved_actions);
	memcpy(saved_actions, current->sighand->action,
	       sizeof(*saved_actions) * _NSIG);
	signal_control_lock(current, &flags);
	task_clear_jobctl_trapping(current);
	current->jobctl = 0;
	task_set_jobctl_pending(current, JOBCTL_TRAP_STOP);
	task_clear_jobctl_pending(current, JOBCTL_TRAP_STOP);
	current->jobctl = JOBCTL_STOP_PENDING | JOBCTL_STOP_CONSUME;
	current->signal->group_stop_count = 1;
	current->signal->flags &= ~SIGNAL_STOP_STOPPED;
	task_participate_group_stop(current);

	current->jobctl = SIGTSTP;
	current->signal->group_stop_count = 1;
	task_join_group_stop(current);
	task_clear_jobctl_pending(current, JOBCTL_STOP_PENDING);
	sigaddset(&current->pending.signal, SIGUSR1);
	sigaddset(&current->signal->shared_pending.signal, SIGUSR1);
	signal_control_unlock(current, flags);

	flush_signals(current);
	ignore_signals(current);
	flush_signal_handlers(current, 1);
	kernel_sigaction(SIGUSR1, SIG_DFL);
	signal_control_fill_action(&installed, signal_control_test_handler);
	do_sigaction(SIGUSR1, &installed, NULL);

	sigemptyset(&mask);
	sigaddset(&mask, SIGKILL);
	sigaddset(&mask, SIGSTOP);
	sigaddset(&mask, SIGUSR2);
	signal_control_lock(current, &flags);
	__set_task_blocked(current, &mask);
	signal_control_unlock(current, flags);
	set_current_blocked(&mask);
	__set_current_blocked(&mask);
	sigprocmask(SIG_SETMASK, &saved_blocked, NULL);
	check_ptrace_options(0);
	ptrace_setoptions(current, PTRACE_O_TRACESYSGOOD);
	ptrace_setoptions(current, 0);
	clear_siginfo(&source);
	source.si_signo = SIGUSR1;
	signal_control_lock(current, &flags);
	current->last_siginfo = &source;
	signal_control_unlock(current, flags);
	ptrace_getsiginfo(current, &result);
	ptrace_setsiginfo(current, &source);

	rust_signal_control_test_capture(false);
	for (entry = RUST_SIGNAL_CONTROL_TEST_ENTRY_TASK_SET_JOBCTL_PENDING;
	     entry <= RUST_SIGNAL_CONTROL_TEST_ENTRY_COUNT; entry++)
		KUNIT_EXPECT_GT_MSG(test, signal_control_complete_count(entry),
				    0, "entry %u", entry);
	KUNIT_EXPECT_EQ(test, 0, rust_signal_control_test_failure_count());

	if (!sigequalsets(&current->blocked, &saved_blocked))
		sigprocmask(SIG_SETMASK, &saved_blocked, NULL);
	signal_control_lock(current, &flags);
	memcpy(current->sighand->action, saved_actions,
	       sizeof(*saved_actions) * _NSIG);
	current->jobctl = saved_jobctl;
	current->ptrace = saved_ptrace;
	current->last_siginfo = saved_last;
	current->signal->group_stop_count = saved_group_stop_count;
	current->signal->flags = saved_signal_flags;
	signal_control_unlock(current, flags);
}

static void signal_control_state_failure_matrix(struct kunit *test)
{
	u32 entry;
	u32 stage;
	u32 count;

	rust_signal_control_test_scope(true);
	for (entry = RUST_SIGNAL_CONTROL_TEST_ENTRY_TASK_SET_JOBCTL_PENDING;
	     entry <= RUST_SIGNAL_CONTROL_TEST_ENTRY_COUNT; entry++) {
		for (stage = RUST_SIGNAL_CONTROL_TEST_STAGE_ENTRY;
		     stage <= RUST_SIGNAL_CONTROL_TEST_STAGE_PROGRESS;
		     stage++) {
			rust_signal_control_test_reset();
			KUNIT_EXPECT_TRUE(
				test, rust_signal_control_test_state_clear());
			rust_signal_control_test_fail_next(entry, stage);
			KUNIT_EXPECT_FALSE(
				test, rust_signal_control_test_state_clear());
			rust_signal_control_test_exercise(entry);

			KUNIT_EXPECT_EQ(
				test, 1,
				rust_signal_control_test_failure_count());
			count = rust_signal_control_test_count(
				entry, RUST_SIGNAL_CONTROL_TEST_STAGE_ENTRY);
			KUNIT_EXPECT_GT(test, count, 0);
			count = rust_signal_control_test_count(
				entry, RUST_SIGNAL_CONTROL_TEST_STAGE_ROLLBACK);
			KUNIT_EXPECT_GT(test, count, 0);
			count = rust_signal_control_test_count(
				entry, RUST_SIGNAL_CONTROL_TEST_STAGE_COMPLETE);
			KUNIT_EXPECT_EQ(test, 0, count);
		}
	}
}

static void signal_control_state_rollback(struct kunit *test)
{
	struct k_sigaction action;
	struct k_sigaction saved = current->sighand->action[SIGUSR2 - 1];
	sigset_t before = current->blocked;
	sigset_t requested;
	u32 count;

	signal_control_fill_action(&action, signal_control_test_handler);
	sigemptyset(&requested);
	sigaddset(&requested, SIGUSR2);
	rust_signal_control_test_scope(true);
	rust_signal_control_test_reset();
	rust_signal_control_test_fail_next(
		RUST_SIGNAL_CONTROL_TEST_ENTRY_DO_SIGACTION,
		RUST_SIGNAL_CONTROL_TEST_STAGE_PROGRESS);
	rust_signal_control_test_capture(true);
	KUNIT_EXPECT_EQ(test, -EINVAL, do_sigaction(SIGUSR2, &action, NULL));
	KUNIT_EXPECT_EQ(test, (unsigned long)saved.sa.sa_handler,
			(unsigned long)current->sighand->action[SIGUSR2 - 1]
				.sa.sa_handler);
	rust_signal_control_test_capture(false);
	KUNIT_EXPECT_EQ(test, 1, rust_signal_control_test_failure_count());
	count = rust_signal_control_test_count(
		RUST_SIGNAL_CONTROL_TEST_ENTRY_DO_SIGACTION,
		RUST_SIGNAL_CONTROL_TEST_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);

	rust_signal_control_test_reset();
	rust_signal_control_test_fail_next(
		RUST_SIGNAL_CONTROL_TEST_ENTRY_SIGPROCMASK,
		RUST_SIGNAL_CONTROL_TEST_STAGE_ENTRY);
	rust_signal_control_test_capture(true);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			sigprocmask(SIG_BLOCK, &requested, NULL));
	rust_signal_control_test_capture(false);
	KUNIT_EXPECT_TRUE(test, sigequalsets(&current->blocked, &before));
	KUNIT_EXPECT_EQ(test, 1, rust_signal_control_test_failure_count());
}

static void signal_control_state_stage_order(struct kunit *test)
{
	u32 entry;
	u32 count;

	rust_signal_control_test_scope(true);
	rust_signal_control_test_reset();
	rust_signal_control_test_observe_all();
	for (entry = RUST_SIGNAL_CONTROL_TEST_ENTRY_TASK_SET_JOBCTL_PENDING;
	     entry <= RUST_SIGNAL_CONTROL_TEST_ENTRY_COUNT; entry++) {
		count = rust_signal_control_test_count(
			entry, RUST_SIGNAL_CONTROL_TEST_STAGE_ENTRY);
		KUNIT_EXPECT_GT(test, count, 0);
		count = rust_signal_control_test_count(
			entry, RUST_SIGNAL_CONTROL_TEST_STAGE_PROGRESS);
		KUNIT_EXPECT_GT(test, count, 0);
		count = rust_signal_control_test_count(
			entry, RUST_SIGNAL_CONTROL_TEST_STAGE_COMPLETE);
		KUNIT_EXPECT_GT(test, count, 0);
		count = rust_signal_control_test_count(
			entry, RUST_SIGNAL_CONTROL_TEST_STAGE_ROLLBACK);
		KUNIT_EXPECT_EQ(test, 0, count);
	}
	KUNIT_EXPECT_EQ(test, 0, rust_signal_control_test_failure_count());
}
#endif

static struct kunit_case signal_control_state_cases[] = {
	KUNIT_CASE(signal_control_state_actions_and_masks),
	KUNIT_CASE(signal_control_state_handlers_and_pending),
	KUNIT_CASE(signal_control_state_jobctl_and_group_stop),
	KUNIT_CASE(signal_control_state_ptrace_control),
	KUNIT_CASE(signal_control_state_concurrent),
	KUNIT_CASE(signal_control_state_repeat),
#ifdef CONFIG_RUST_SIGNAL_CONTROL_STATE
	KUNIT_CASE(signal_control_state_direct_entries),
	KUNIT_CASE(signal_control_state_failure_matrix),
	KUNIT_CASE(signal_control_state_rollback),
	KUNIT_CASE(signal_control_state_stage_order),
#endif
	{}
};

static struct kunit_suite signal_control_state_suite = {
	.name = "signal_control_state",
	.test_cases = signal_control_state_cases,
};

kunit_test_suite(signal_control_state_suite);
