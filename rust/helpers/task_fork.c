// SPDX-License-Identifier: GPL-2.0

#include <linux/acct.h>
#include <linux/audit.h>
#include <linux/capability.h>
#include <linux/cgroup.h>
#include <linux/cn_proc.h>
#include <linux/delayacct.h>
#include <linux/fdtable.h>
#include <linux/file.h>
#include <linux/fs_struct.h>
#include <linux/ftrace.h>
#include <linux/futex.h>
#include <linux/io_uring.h>
#include <linux/init_task.h>
#include <linux/kstack_erase.h>
#include <linux/kthread.h>
#include <linux/livepatch.h>
#include <linux/memcontrol.h>
#include <linux/mempolicy.h>
#include <linux/nsproxy.h>
#include <linux/oom.h>
#include <linux/perf_event.h>
#include <linux/pid.h>
#include <linux/pid_namespace.h>
#include <linux/ptrace.h>
#include <linux/rseq.h>
#include <linux/sched/exec_state.h>
#include <linux/sched/mm.h>
#include <linux/sched/signal.h>
#include <linux/sched/stat.h>
#include <linux/sched/task.h>
#include <linux/sched/task_stack.h>
#include <linux/seccomp.h>
#include <linux/security.h>
#include <linux/sem.h>
#include <linux/shm.h>
#include <linux/signal.h>
#include <linux/task-fork-control-rust.h>
#include <linux/task_io_accounting_ops.h>
#include <linux/tsacct_kern.h>
#include <linux/tick.h>
#include <linux/timekeeping.h>
#include <linux/tty.h>
#include <linux/uaccess.h>
#include <linux/unwind_deferred.h>
#include <linux/user_events.h>
#include <linux/user-return-notifier.h>
#include <linux/vtime.h>

#include <trace/events/sched.h>
#include <trace/events/task.h>
#include <trace/syscall.h>

__rust_helper struct task_struct *rust_helper_task_fork_current(void)
{
	return current;
}

__rust_helper struct pid *rust_helper_task_fork_init_struct_pid(void)
{
	return &init_struct_pid;
}

__rust_helper int rust_helper_task_fork_pid_nr(struct pid *pid)
{
	return pid_nr(pid);
}

__rust_helper struct pid *
rust_helper_task_fork_task_pgrp(struct task_struct *task)
{
	return task_pgrp(task);
}

__rust_helper struct pid *
rust_helper_task_fork_task_session(struct task_struct *task)
{
	return task_session(task);
}

__rust_helper bool rust_helper_task_fork_task_sigpending(void)
{
	return task_sigpending(current);
}

__rust_helper bool rust_helper_task_fork_fatal_signal_pending(void)
{
	return fatal_signal_pending(current);
}

__rust_helper bool rust_helper_task_fork_active_pid_ns_matches_children(void)
{
	return task_active_pid_ns(current) ==
	       current->nsproxy->pid_ns_for_children;
}

__rust_helper bool rust_helper_task_fork_signal_unkillable(void)
{
	return !!(current->signal->flags & SIGNAL_UNKILLABLE);
}

__rust_helper bool rust_helper_task_fork_signal_autoreap(void)
{
	return current->signal->autoreap;
}

__rust_helper bool rust_helper_task_fork_ns_capable_admin(void)
{
	return ns_capable(current_user_ns(), CAP_SYS_ADMIN);
}

__rust_helper bool
rust_helper_task_fork_nproc_overlimit(struct task_struct *task)
{
	return is_rlimit_overlimit(task_ucounts(task), UCOUNT_RLIMIT_NPROC,
				   rlimit(RLIMIT_NPROC));
}

__rust_helper bool
rust_helper_task_fork_can_override_nproc(struct task_struct *task)
{
	return task->real_cred->user == INIT_USER ||
	       capable(CAP_SYS_RESOURCE) || capable(CAP_SYS_ADMIN);
}

__rust_helper void
rust_helper_task_fork_prepare_delayed(struct multiprocess_signals *delayed,
				      bool add_multiprocess)
{
	sigemptyset(&delayed->signal);
	INIT_HLIST_NODE(&delayed->node);

	spin_lock_irq(&current->sighand->siglock);
	if (add_multiprocess)
		hlist_add_head(&delayed->node, &current->signal->multiprocess);
	recalc_sigpending();
	spin_unlock_irq(&current->sighand->siglock);
}

__rust_helper void
rust_helper_task_fork_remove_delayed(struct multiprocess_signals *delayed)
{
	spin_lock_irq(&current->sighand->siglock);
	hlist_del_init(&delayed->node);
	spin_unlock_irq(&current->sighand->siglock);
}

__rust_helper void rust_helper_task_fork_clear_nproc_exceeded(void)
{
	current->flags &= ~PF_NPROC_EXCEEDED;
}

__rust_helper void
rust_helper_task_fork_init_task_pre_io(struct task_struct *task)
{
	delayacct_tsk_init(task);
	task->flags &=
		~(PF_SUPERPRIV | PF_WQ_WORKER | PF_IDLE | PF_NO_SETAFFINITY);
	task->flags |= PF_FORKNOEXEC;
	INIT_LIST_HEAD(&task->children);
	INIT_LIST_HEAD(&task->sibling);

#ifdef CONFIG_PREEMPT_RCU
	task->rcu_read_lock_nesting = 0;
	task->rcu_read_unlock_special.s = 0;
	task->rcu_blocked_node = NULL;
	INIT_LIST_HEAD(&task->rcu_node_entry);
#endif
#ifdef CONFIG_TASKS_RCU
	task->rcu_tasks_holdout = false;
	INIT_LIST_HEAD(&task->rcu_tasks_holdout_list);
	task->rcu_tasks_idle_cpu = -1;
	INIT_LIST_HEAD(&task->rcu_tasks_exit_list);
#endif
#ifdef CONFIG_TASKS_TRACE_RCU
	task->trc_reader_nesting = 0;
#endif

	task->vfork_done = NULL;
	task->files = NULL;
	spin_lock_init(&task->alloc_lock);
	init_sigpending(&task->pending);

	task->utime = 0;
	task->stime = 0;
	task->gtime = 0;
#ifdef CONFIG_ARCH_HAS_SCALED_CPUTIME
	task->utimescaled = 0;
	task->stimescaled = 0;
#endif
	prev_cputime_init(&task->prev_cputime);

#ifdef CONFIG_VIRT_CPU_ACCOUNTING_GEN
	seqcount_init(&task->vtime.seqcount);
	task->vtime.starttime = 0;
	task->vtime.state = VTIME_INACTIVE;
#endif
}

__rust_helper int
rust_helper_task_fork_copy_exec_state(u64 clone_flags, struct task_struct *task)
{
	struct task_exec_state *exec_state;

	if (clone_flags & CLONE_VM) {
		exec_state =
			rcu_dereference_protected(current->exec_state, true);
		refcount_inc(&exec_state->count);
		rcu_assign_pointer(task->exec_state, exec_state);
		return 0;
	}

	return task_exec_state_copy(task);
}

__rust_helper void rust_helper_task_fork_ftrace_graph(struct task_struct *task)
{
	ftrace_graph_init_task(task);
}

__rust_helper void rust_helper_task_fork_set_name(struct task_struct *task,
						  const char *name)
{
	strscpy_pad(task->comm, name, sizeof(task->comm));
}

__rust_helper void
rust_helper_task_fork_set_user_worker_blocked(struct task_struct *task)
{
	siginitsetinv(&task->blocked, sigmask(SIGKILL) | sigmask(SIGSTOP));
}

__rust_helper void rust_helper_task_fork_init_early(struct task_struct *task)
{
	raw_spin_lock_init(&task->pi_lock);
#ifdef CONFIG_RT_MUTEXES
	task->pi_waiters = RB_ROOT_CACHED;
	task->pi_top_task = NULL;
	task->pi_blocked_on = NULL;
#endif
	raw_spin_lock_init(&task->blocked_lock);
	lockdep_assert_irqs_enabled();
#ifdef CONFIG_PROVE_LOCKING
	DEBUG_LOCKS_WARN_ON(!task->softirqs_enabled);
#endif
}

__rust_helper int rust_helper_task_fork_init_io_uring(struct task_struct *task)
{
#ifdef CONFIG_IO_URING
	task->io_uring = NULL;
	return io_uring_fork(task);
#else
	return 0;
#endif
}

__rust_helper void
rust_helper_task_fork_init_task_post_io(struct task_struct *task)
{
	task->default_timer_slack_ns = current->timer_slack_ns;
#ifdef CONFIG_PSI
	task->psi_flags = 0;
#endif

	task_io_accounting_init(&task->ioac);
	acct_clear_integrals(task);
	posix_cputimers_init(&task->posix_cputimers);
	tick_dep_init_task(task);

	task->io_context = NULL;
	audit_set_context(task, NULL);
	cgroup_fork(task);
}

__rust_helper bool
rust_helper_task_fork_set_kthread_struct(struct task_struct *task)
{
	return set_kthread_struct(task);
}

__rust_helper int rust_helper_task_fork_init_mempolicy(struct task_struct *task)
{
#ifdef CONFIG_NUMA
	task->mempolicy = mpol_dup(task->mempolicy);
	if (IS_ERR(task->mempolicy)) {
		int ret = PTR_ERR(task->mempolicy);

		task->mempolicy = NULL;
		return ret;
	}
#endif
	return 0;
}

__rust_helper void rust_helper_task_fork_init_policy(struct task_struct *task)
{
#ifdef CONFIG_CPUSETS
	task->cpuset_mem_spread_rotor = NUMA_NO_NODE;
	seqcount_spinlock_init(&task->mems_allowed_seq, &task->alloc_lock);
#endif
#ifdef CONFIG_TRACE_IRQFLAGS
	memset(&task->irqtrace, 0, sizeof(task->irqtrace));
	task->irqtrace.hardirq_disable_ip = _THIS_IP_;
	task->irqtrace.softirq_enable_ip = _THIS_IP_;
	task->softirqs_enabled = 1;
	task->softirq_context = 0;
#endif

	task->pagefault_disabled = 0;
	lockdep_init_task(task);
	task->blocked_on = NULL;
	task->blocked_donor = NULL;

#ifdef CONFIG_BCACHE
	task->sequential_io = 0;
	task->sequential_io_avg = 0;
#endif
	unwind_task_init(task);
}

__rust_helper void rust_helper_task_fork_shm_init(struct task_struct *task)
{
	shm_init_task(task);
}

__rust_helper int
rust_helper_task_fork_perf_event_init(struct task_struct *task, u64 clone_flags)
{
	return perf_event_init_task(task, clone_flags);
}

__rust_helper int rust_helper_task_fork_copy_fs(u64 clone_flags,
						struct task_struct *task,
						bool umh, bool idle)
{
	struct fs_struct *fs;

	if (umh) {
		if (clone_flags & (CLONE_NEWNS | CLONE_FS))
			return -EINVAL;
		if (current->nsproxy->mnt_ns != &init_mnt_ns)
			return -EINVAL;
		fs = userspace_init_fs;
	} else if (idle) {
		fs = &init_fs;
	} else {
		fs = current->fs;
		VFS_WARN_ON_ONCE(current->fs != current->real_fs);
	}

	if (clone_flags & CLONE_FS) {
		read_seqlock_excl(&fs->seq);
		if (fs->in_exec) {
			read_sequnlock_excl(&fs->seq);
			return -EAGAIN;
		}
		fs->users++;
		read_sequnlock_excl(&fs->seq);
		task->real_fs = fs;
		task->fs = fs;
		return 0;
	}

	task->real_fs = copy_fs_struct(fs);
	task->fs = task->real_fs;
	return task->fs ? 0 : -ENOMEM;
}

__rust_helper int rust_helper_task_fork_copy_files(u64 clone_flags,
						   struct task_struct *task,
						   bool no_files)
{
	struct files_struct *oldf = current->files;
	struct files_struct *newf;

	if (!oldf)
		return 0;
	if (no_files) {
		task->files = NULL;
		return 0;
	}
	if (clone_flags & CLONE_FILES) {
		atomic_inc(&oldf->count);
		task->files = oldf;
		return 0;
	}

	newf = dup_fd(oldf, NULL);
	if (IS_ERR(newf))
		return PTR_ERR(newf);
	task->files = newf;
	return 0;
}

__rust_helper int rust_helper_task_fork_copy_sighand(u64 clone_flags,
						     struct task_struct *task)
{
	struct sighand_struct *sighand;

	if (clone_flags & CLONE_SIGHAND) {
		refcount_inc(&current->sighand->count);
		return 0;
	}
	sighand = kmem_cache_alloc(sighand_cachep, GFP_KERNEL);
	rcu_assign_pointer(task->sighand, sighand);
	if (!sighand)
		return -ENOMEM;

	refcount_set(&sighand->count, 1);
	spin_lock_irq(&current->sighand->siglock);
	memcpy(sighand->action, current->sighand->action,
	       sizeof(sighand->action));
	spin_unlock_irq(&current->sighand->siglock);
	if (clone_flags & CLONE_CLEAR_SIGHAND)
		flush_signal_handlers(task, 0);
	return 0;
}

__rust_helper int rust_helper_task_fork_copy_io(u64 clone_flags,
						struct task_struct *task)
{
	return copy_io(clone_flags, task);
}

__rust_helper int rust_helper_task_fork_put_user_pidfd(int pidfd,
						       int __user *uaddr)
{
	return put_user(pidfd, uaddr);
}

__rust_helper void rust_helper_task_fork_init_post_pid(struct task_struct *task,
						       bool reset_sas)
{
#ifdef CONFIG_BLOCK
	task->plug = NULL;
	task->flags &= ~PF_BLOCK_TS;
#endif
	futex_init_task(task);
	if (reset_sas)
		sas_ss_reset(task);
	user_disable_single_step(task);
	clear_task_syscall_work(task, SYSCALL_TRACE);
#if defined(CONFIG_GENERIC_ENTRY) || defined(TIF_SYSCALL_EMU)
	clear_task_syscall_work(task, SYSCALL_EMU);
#endif
	clear_tsk_latency_tracing(task);
}

__rust_helper void
rust_helper_task_fork_init_post_cgroup(struct task_struct *task)
{
	task->nr_dirtied = 0;
	task->nr_dirtied_pause = 128 >> (PAGE_SHIFT - 10);
	task->dirty_paused_when = 0;
	task->pdeath_signal = 0;
	task->task_works = NULL;
	clear_posix_cputimers_work(task);
#ifdef CONFIG_KRETPROBES
	task->kretprobe_instances.first = NULL;
#endif
#ifdef CONFIG_RETHOOK
	task->rethooks.first = NULL;
#endif
}

__rust_helper void
rust_helper_task_fork_copy_oom_score_adj(u64 clone_flags,
					 struct task_struct *task)
{
	if (!task->mm)
		return;
	if ((clone_flags & (CLONE_VM | CLONE_THREAD | CLONE_VFORK)) != CLONE_VM)
		return;

	mutex_lock(&oom_adj_mutex);
	mm_flags_set(MMF_MULTIPROCESS, task->mm);
	task->signal->oom_score_adj = current->signal->oom_score_adj;
	task->signal->oom_score_adj_min = current->signal->oom_score_adj_min;
	mutex_unlock(&oom_adj_mutex);
}

__rust_helper void rust_helper_task_fork_lock_tasklist(void)
{
	write_lock_irq(&tasklist_lock);
}

__rust_helper void rust_helper_task_fork_unlock_tasklist(void)
{
	write_unlock_irq(&tasklist_lock);
}

__rust_helper void rust_helper_task_fork_lock_sighand(struct task_struct *task)
{
	spin_lock(&task->sighand->siglock);
}

__rust_helper void
rust_helper_task_fork_unlock_sighand(struct task_struct *task)
{
	spin_unlock(&task->sighand->siglock);
}

__rust_helper void rust_helper_task_fork_klp_copy(struct task_struct *task)
{
	klp_copy_process(task);
}

__rust_helper void
rust_helper_task_fork_sched_core_fork(struct task_struct *task)
{
	sched_core_fork(task);
}

__rust_helper void rust_helper_task_fork_rv_task(struct task_struct *task)
{
#ifdef CONFIG_RV
	memset(&task->rv, 0, sizeof(task->rv));
#endif
}

__rust_helper void rust_helper_task_fork_rseq(struct task_struct *task,
					      u64 clone_flags)
{
	rseq_fork(task, clone_flags);
}

__rust_helper bool
rust_helper_task_fork_thread_group_leader(struct task_struct *task)
{
	return thread_group_leader(task);
}

__rust_helper bool rust_helper_task_fork_pid_namespace_active(struct pid *pid)
{
	return !!(ns_of_pid(pid)->pid_allocated & PIDNS_ADDING);
}

__rust_helper void rust_helper_task_fork_copy_seccomp(struct task_struct *task)
{
#ifdef CONFIG_SECCOMP
	assert_spin_locked(&current->sighand->siglock);
	get_seccomp_filter(current);
	task->seccomp = current->seccomp;
	if (task_no_new_privs(current))
		task_set_no_new_privs(task);
	if (task->seccomp.mode != SECCOMP_MODE_DISABLED)
		set_task_syscall_work(task, SECCOMP);
#endif
}

__rust_helper void
rust_helper_task_fork_set_no_new_privs(struct task_struct *task)
{
	task_set_no_new_privs(task);
}

__rust_helper void
rust_helper_task_fork_init_pid_links(struct task_struct *task)
{
	enum pid_type type;

	for (type = PIDTYPE_PID; type < PIDTYPE_MAX; ++type)
		INIT_HLIST_NODE(&task->pid_links[type]);
}

__rust_helper void rust_helper_task_fork_ptrace_init(struct task_struct *task,
						     bool trace)
{
	ptrace_init_task(task, trace);
}

__rust_helper void rust_helper_task_fork_init_task_pid(struct task_struct *task,
						       unsigned int type,
						       struct pid *pid)
{
	if (type == PIDTYPE_PID)
		task->thread_pid = pid;
	else
		task->signal->pids[type] = pid;
}

__rust_helper void rust_helper_task_fork_attach_pid(struct task_struct *task,
						    unsigned int type)
{
	attach_pid(task, type);
}

__rust_helper bool rust_helper_task_fork_is_child_reaper(struct pid *pid)
{
	return is_child_reaper(pid);
}

__rust_helper void
rust_helper_task_fork_set_child_reaper(struct pid *pid,
				       struct task_struct *child)
{
	struct pid_namespace *ns = ns_of_pid(pid);

	ASSERT_EXCLUSIVE_WRITER(ns->child_reaper);
	WRITE_ONCE(ns->child_reaper, child);
	child->signal->flags |= SIGNAL_UNKILLABLE;
}

__rust_helper struct tty_struct *rust_helper_task_fork_get_parent_tty(void)
{
	return tty_kref_get(current->signal->tty);
}

__rust_helper struct signal_struct *
rust_helper_task_fork_real_parent_signal(struct task_struct *task)
{
	return task->real_parent->signal;
}

__rust_helper void rust_helper_task_fork_add_child(struct task_struct *task)
{
	list_add_tail(&task->sibling, &task->real_parent->children);
}

__rust_helper void rust_helper_task_fork_add_task(struct task_struct *task)
{
	list_add_tail_rcu(&task->tasks, &init_task.tasks);
}

__rust_helper void rust_helper_task_fork_inc_process_count(void)
{
	__this_cpu_inc(process_counts);
}

__rust_helper void
rust_helper_task_fork_inc_thread_counts(struct signal_struct *signal)
{
	signal->nr_threads++;
	signal->quick_threads++;
	atomic_inc(&signal->live);
	refcount_inc(&signal->sigcnt);
}

__rust_helper void
rust_helper_task_fork_join_group_stop(struct task_struct *task)
{
	task_join_group_stop(task);
}

__rust_helper void rust_helper_task_fork_add_thread(struct task_struct *task)
{
	list_add_tail_rcu(&task->thread_node, &task->signal->thread_head);
}

__rust_helper void rust_helper_task_fork_inc_total_forks(void)
{
	total_forks++;
}

__rust_helper void rust_helper_task_fork_inc_nr_threads(void)
{
	nr_threads++;
}

__rust_helper void
rust_helper_task_fork_del_delayed_locked(struct multiprocess_signals *sig)
{
	hlist_del_init(&sig->node);
}

__rust_helper int rust_helper_task_fork_futex_hash_allocate_default(void)
{
	return futex_hash_allocate_default();
}

__rust_helper u64 rust_helper_task_fork_start_time(void)
{
	return ktime_get_ns();
}

__rust_helper u64 rust_helper_task_fork_start_boottime(void)
{
	return ktime_get_boottime_ns();
}

__rust_helper void
rust_helper_task_fork_update_syscall_tracepoint(struct task_struct *task)
{
	syscall_tracepoint_update(task);
}

__rust_helper void rust_helper_task_fork_fd_install(int pidfd,
						    struct file *pidfile)
{
	fd_install(pidfd, pidfile);
}

__rust_helper void
rust_helper_task_fork_proc_connector(struct task_struct *task)
{
	proc_fork_connector(task);
}

__rust_helper void rust_helper_task_fork_perf_fork(struct task_struct *task)
{
	perf_event_fork(task);
}

__rust_helper void rust_helper_task_fork_trace_newtask(struct task_struct *task,
						       u64 clone_flags)
{
	trace_task_newtask(task, clone_flags);
}

__rust_helper void rust_helper_task_fork_uprobe_copy(struct task_struct *task,
						     u64 clone_flags)
{
	uprobe_copy_process(task, clone_flags);
}

__rust_helper void rust_helper_task_fork_user_events(struct task_struct *task,
						     u64 clone_flags)
{
	user_events_fork(task, clone_flags);
}

__rust_helper void
rust_helper_task_fork_stackleak_init(struct task_struct *task)
{
	stackleak_task_init(task);
}

__rust_helper void rust_helper_task_fork_cleanup_core(struct task_struct *task)
{
	sched_core_free(task);
}

__rust_helper void
rust_helper_task_fork_cleanup_cgroup(struct task_struct *task,
				     struct kernel_clone_args *args)
{
	cgroup_cancel_fork(task, args);
}

__rust_helper void rust_helper_task_fork_cleanup_pidfd(struct file *pidfile,
						       int pidfd)
{
	fput(pidfile);
	put_unused_fd(pidfd);
}

__rust_helper void rust_helper_task_fork_cleanup_pid(struct pid *pid)
{
	if (pid != &init_struct_pid)
		free_pid(pid);
}

__rust_helper void
rust_helper_task_fork_cleanup_thread(struct task_struct *task)
{
	exit_thread(task);
}

__rust_helper void rust_helper_task_fork_cleanup_io(struct task_struct *task)
{
	if (task->io_context)
		exit_io_context(task);
}

__rust_helper void
rust_helper_task_fork_cleanup_namespaces(struct task_struct *task)
{
	exit_nsproxy_namespaces(task);
}

__rust_helper void rust_helper_task_fork_cleanup_mm(struct task_struct *task)
{
	sched_cache_fork_cleanup(task);
	if (task->mm) {
#ifdef CONFIG_MEMCG
		if (task->mm->owner == task)
			WRITE_ONCE(task->mm->owner, NULL);
#endif
		mmput(task->mm);
	}
}

__rust_helper void
rust_helper_task_fork_cleanup_sighand(struct task_struct *task)
{
	__cleanup_sighand(task->sighand);
}

__rust_helper void rust_helper_task_fork_cleanup_fs(struct task_struct *task)
{
	exit_fs(task);
}

__rust_helper void
rust_helper_task_fork_cleanup_semundo(struct task_struct *task)
{
	exit_sem(task);
}

__rust_helper void
rust_helper_task_fork_cleanup_security(struct task_struct *task)
{
	security_task_free(task);
}

__rust_helper void rust_helper_task_fork_cleanup_audit(struct task_struct *task)
{
	audit_free(task);
}

__rust_helper void rust_helper_task_fork_cleanup_perf(struct task_struct *task)
{
	perf_event_free_task(task);
}

__rust_helper void rust_helper_task_fork_cleanup_sched(struct task_struct *task)
{
	sched_cancel_fork(task);
	exit_files(task);
}

__rust_helper void
rust_helper_task_fork_cleanup_policy(struct task_struct *task)
{
	lockdep_free_task(task);
#ifdef CONFIG_NUMA
	mpol_put(task->mempolicy);
#endif
}

__rust_helper void
rust_helper_task_fork_cleanup_delayacct(struct task_struct *task)
{
	io_uring_free(task);
	delayacct_tsk_free(task);
}

__rust_helper void
rust_helper_task_fork_cleanup_credentials(struct task_struct *task)
{
	dec_rlimit_ucounts(task_ucounts(task), UCOUNT_RLIMIT_NPROC, 1);
	exit_cred_namespaces(task);
	exit_creds(task);
}
