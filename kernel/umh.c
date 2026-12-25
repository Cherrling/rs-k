// SPDX-License-Identifier: GPL-2.0-only
/*
 * umh - the kernel usermode helper
 */
#include <linux/module.h>
#include <linux/sched.h>
#include <linux/sched/task.h>
#include <linux/binfmts.h>
#include <linux/syscalls.h>
#include <linux/unistd.h>
#include <linux/kmod.h>
#include <linux/slab.h>
#include <linux/completion.h>
#include <linux/cred.h>
#include <linux/file.h>
#include <linux/fs_struct.h>
#include <linux/workqueue.h>
#include <linux/security.h>
#include <linux/mount.h>
#include <linux/kernel.h>
#include <linux/init.h>
#include <linux/resource.h>
#include <linux/notifier.h>
#include <linux/suspend.h>
#include <linux/rwsem.h>
#include <linux/ptrace.h>
#include <linux/async.h>
#include <linux/uaccess.h>
#include <linux/initrd.h>
#include <linux/freezer.h>

#include <trace/events/module.h>

#include <linux/usermode-helper-state-rust.h>

static kernel_cap_t usermodehelper_bset = CAP_FULL_SET;
static kernel_cap_t usermodehelper_inheritable = CAP_FULL_SET;
static DEFINE_SPINLOCK(umh_sysctl_lock);
static DECLARE_RWSEM(umhelper_sem);

#ifndef CONFIG_RUST_USERMODE_HELPER_STATE

static noinline void call_usermodehelper_freeinfo(struct subprocess_info *info)
{
	if (info->cleanup)
		(*info->cleanup)(info);
	kfree(info);
}

static noinline void umh_complete(struct subprocess_info *sub_info)
{
	struct completion *comp = xchg(&sub_info->complete, NULL);
	/*
	 * See call_usermodehelper_exec(). If xchg() returns NULL
	 * we own sub_info, the UMH_KILLABLE caller has gone away
	 * or the caller used UMH_NO_WAIT.
	 */
	if (comp)
		complete(comp);
	else
		call_usermodehelper_freeinfo(sub_info);
}

/*
 * This is the task which runs the usermode application
 */
static int call_usermodehelper_exec_async(void *data)
{
	struct subprocess_info *sub_info = data;
	struct cred *new;
	int retval;

	spin_lock_irq(&current->sighand->siglock);
	flush_signal_handlers(current, 1);
	spin_unlock_irq(&current->sighand->siglock);

	/*
	 * Usermodehelper threads get a copy of userspace init's
	 * fs_struct. Reset umask to the default.
	 */
	current->fs->umask = 0022;

	/*
	 * Our parent (unbound workqueue) runs with elevated scheduling
	 * priority. Avoid propagating that into the userspace child.
	 */
	set_user_nice(current, 0);

	retval = -ENOMEM;
	new = prepare_kernel_cred(current);
	if (!new)
		goto out;

	spin_lock(&umh_sysctl_lock);
	new->cap_bset = cap_intersect(usermodehelper_bset, new->cap_bset);
	new->cap_inheritable = cap_intersect(usermodehelper_inheritable,
					     new->cap_inheritable);
	spin_unlock(&umh_sysctl_lock);

	if (sub_info->init) {
		retval = sub_info->init(sub_info, new);
		if (retval) {
			abort_creds(new);
			goto out;
		}
	}

	commit_creds(new);

	wait_for_initramfs();
	retval = kernel_execve(sub_info->path,
			       (const char *const *)sub_info->argv,
			       (const char *const *)sub_info->envp);
out:
	sub_info->retval = retval;
	/*
	 * call_usermodehelper_exec_sync() will call umh_complete
	 * if UHM_WAIT_PROC.
	 */
	if (!(sub_info->wait & UMH_WAIT_PROC))
		umh_complete(sub_info);
	if (!retval)
		return 0;
	do_exit(0);
}

/* Handles UMH_WAIT_PROC.  */
static noinline void
call_usermodehelper_exec_sync(struct subprocess_info *sub_info)
{
	pid_t pid;

	/* If SIGCLD is ignored do_wait won't populate the status. */
	kernel_sigaction(SIGCHLD, SIG_DFL);
	pid = user_mode_thread(call_usermodehelper_exec_async, sub_info, SIGCHLD);
	if (pid < 0)
		sub_info->retval = pid;
	else
		kernel_wait(pid, &sub_info->retval);

	/* Restore default kernel sig handler */
	kernel_sigaction(SIGCHLD, SIG_IGN);
	umh_complete(sub_info);
}

/*
 * We need to create the usermodehelper kernel thread from a task that is affine
 * to an optimized set of CPUs (or nohz housekeeping ones) such that they
 * inherit a widest affinity irrespective of call_usermodehelper() callers with
 * possibly reduced affinity (eg: per-cpu workqueues). We don't want
 * usermodehelper targets to contend a busy CPU.
 *
 * Unbound workqueues provide such wide affinity and allow to block on
 * UMH_WAIT_PROC requests without blocking pending request (up to some limit).
 *
 * Besides, workqueues provide the privilege level that caller might not have
 * to perform the usermodehelper request.
 *
 */
static void call_usermodehelper_exec_work(struct work_struct *work)
{
	struct subprocess_info *sub_info =
		container_of(work, struct subprocess_info, work);

	if (sub_info->wait & UMH_WAIT_PROC) {
		call_usermodehelper_exec_sync(sub_info);
	} else {
		pid_t pid;
		/*
		 * Use CLONE_PARENT to reparent it to kthreadd; we do not
		 * want to pollute current->children, and we need a parent
		 * that always ignores SIGCHLD to ensure auto-reaping.
		 */
		pid = user_mode_thread(call_usermodehelper_exec_async, sub_info,
				       CLONE_PARENT | SIGCHLD);
		if (pid < 0) {
			sub_info->retval = pid;
			umh_complete(sub_info);
		}
	}
}

#endif /* !CONFIG_RUST_USERMODE_HELPER_STATE */

/*
 * If set, call_usermodehelper_exec() will exit immediately returning -EBUSY
 * (used for preventing user land processes from being created after the user
 * land has been frozen during a system-wide hibernation or suspend operation).
 * Should always be manipulated under umhelper_sem acquired for write.
 */
static enum umh_disable_depth usermodehelper_disabled = UMH_DISABLED;

/* Number of helpers running */
static atomic_t running_helpers = ATOMIC_INIT(0);

/*
 * Wait queue head used by usermodehelper_disable() to wait for all running
 * helpers to finish.
 */
static DECLARE_WAIT_QUEUE_HEAD(running_helpers_waitq);

/*
 * Used by usermodehelper_read_lock_wait() to wait for usermodehelper_disabled
 * to become 'false'.
 */
static DECLARE_WAIT_QUEUE_HEAD(usermodehelper_disabled_waitq);

/*
 * Time to wait for running_helpers to become zero before the setting of
 * usermodehelper_disabled in usermodehelper_disable() fails
 */
#define RUNNING_HELPERS_TIMEOUT	(5 * HZ)

#ifdef CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST
static unsigned long umh_test_running_timeout = RUNNING_HELPERS_TIMEOUT;
#endif

#ifndef CONFIG_RUST_USERMODE_HELPER_STATE
int usermodehelper_read_trylock(void)
{
	DEFINE_WAIT(wait);
	int ret = 0;

	down_read(&umhelper_sem);
	for (;;) {
		prepare_to_wait(&usermodehelper_disabled_waitq, &wait,
				TASK_INTERRUPTIBLE);
		if (!usermodehelper_disabled)
			break;

		if (usermodehelper_disabled == UMH_DISABLED)
			ret = -EAGAIN;

		up_read(&umhelper_sem);

		if (ret)
			break;

		schedule();
		try_to_freeze();

		down_read(&umhelper_sem);
	}
	finish_wait(&usermodehelper_disabled_waitq, &wait);
	return ret;
}
#endif
EXPORT_SYMBOL_GPL(usermodehelper_read_trylock);

#ifndef CONFIG_RUST_USERMODE_HELPER_STATE
long usermodehelper_read_lock_wait(long timeout)
{
	DEFINE_WAIT(wait);

	if (timeout < 0)
		return -EINVAL;

	down_read(&umhelper_sem);
	for (;;) {
		prepare_to_wait(&usermodehelper_disabled_waitq, &wait,
				TASK_UNINTERRUPTIBLE);
		if (!usermodehelper_disabled)
			break;

		up_read(&umhelper_sem);

		timeout = schedule_timeout(timeout);
		if (!timeout)
			break;

		down_read(&umhelper_sem);
	}
	finish_wait(&usermodehelper_disabled_waitq, &wait);
	return timeout;
}
#endif
EXPORT_SYMBOL_GPL(usermodehelper_read_lock_wait);

#ifndef CONFIG_RUST_USERMODE_HELPER_STATE
void usermodehelper_read_unlock(void)
{
	up_read(&umhelper_sem);
}
#endif
EXPORT_SYMBOL_GPL(usermodehelper_read_unlock);

/**
 * __usermodehelper_set_disable_depth - Modify usermodehelper_disabled.
 * @depth: New value to assign to usermodehelper_disabled.
 *
 * Change the value of usermodehelper_disabled (under umhelper_sem locked for
 * writing) and wakeup tasks waiting for it to change.
 */
#ifndef CONFIG_RUST_USERMODE_HELPER_STATE
void __usermodehelper_set_disable_depth(enum umh_disable_depth depth)
{
	down_write(&umhelper_sem);
	usermodehelper_disabled = depth;
	wake_up(&usermodehelper_disabled_waitq);
	up_write(&umhelper_sem);
}

/**
 * __usermodehelper_disable - Prevent new helpers from being started.
 * @depth: New value to assign to usermodehelper_disabled.
 *
 * Set usermodehelper_disabled to @depth and wait for running helpers to exit.
 */
int __usermodehelper_disable(enum umh_disable_depth depth)
{
	long retval;

	if (!depth)
		return -EINVAL;

	down_write(&umhelper_sem);
	usermodehelper_disabled = depth;
	up_write(&umhelper_sem);

	/*
	 * From now on call_usermodehelper_exec() won't start any new
	 * helpers, so it is sufficient if running_helpers turns out to
	 * be zero at one point (it may be increased later, but that
	 * doesn't matter).
	 */
	retval = wait_event_timeout(running_helpers_waitq,
					atomic_read(&running_helpers) == 0,
					RUNNING_HELPERS_TIMEOUT);
	if (retval)
		return 0;

	__usermodehelper_set_disable_depth(UMH_ENABLED);
	return -EAGAIN;
}

static noinline void helper_lock(void)
{
	atomic_inc(&running_helpers);
	smp_mb__after_atomic();
}

static noinline void helper_unlock(void)
{
	if (atomic_dec_and_test(&running_helpers))
		wake_up(&running_helpers_waitq);
}

#endif /* !CONFIG_RUST_USERMODE_HELPER_STATE */

/**
 * call_usermodehelper_setup - prepare to call a usermode helper
 * @path: path to usermode executable
 * @argv: arg vector for process
 * @envp: environment for process
 * @gfp_mask: gfp mask for memory allocation
 * @init: an init function
 * @cleanup: a cleanup function
 * @data: arbitrary context sensitive data
 *
 * Returns either %NULL on allocation failure, or a subprocess_info
 * structure.  This should be passed to call_usermodehelper_exec to
 * exec the process and free the structure.
 *
 * The init function is used to customize the helper process prior to
 * exec.  A non-zero return code causes the process to error out, exit,
 * and return the failure to the calling process
 *
 * The cleanup function is just before the subprocess_info is about to
 * be freed.  This can be used for freeing the argv and envp.  The
 * Function must be runnable in either a process context or the
 * context in which call_usermodehelper_exec is called.
 */
#ifndef CONFIG_RUST_USERMODE_HELPER_STATE
struct subprocess_info *call_usermodehelper_setup(const char *path, char **argv,
		char **envp, gfp_t gfp_mask,
		int (*init)(struct subprocess_info *info, struct cred *new),
		void (*cleanup)(struct subprocess_info *info),
		void *data)
{
	struct subprocess_info *sub_info;
	sub_info = kzalloc_obj(struct subprocess_info, gfp_mask);
	if (!sub_info)
		goto out;

	INIT_WORK(&sub_info->work, call_usermodehelper_exec_work);

#ifdef CONFIG_STATIC_USERMODEHELPER
	sub_info->path = CONFIG_STATIC_USERMODEHELPER_PATH;
#else
	sub_info->path = path;
#endif
	sub_info->argv = argv;
	sub_info->envp = envp;

	sub_info->cleanup = cleanup;
	sub_info->init = init;
	sub_info->data = data;
  out:
	return sub_info;
}
#endif
EXPORT_SYMBOL(call_usermodehelper_setup);

/**
 * call_usermodehelper_exec - start a usermode application
 * @sub_info: information about the subprocess
 * @wait: wait for the application to finish and return status.
 *        when UMH_NO_WAIT don't wait at all, but you get no useful error back
 *        when the program couldn't be exec'ed. This makes it safe to call
 *        from interrupt context.
 *
 * Runs a user-space application.  The application is started
 * asynchronously if wait is not set, and runs as a child of system workqueues.
 * (ie. it runs with full root capabilities and optimized affinity).
 *
 * Note: successful return value does not guarantee the helper was called at
 * all. You can't rely on sub_info->{init,cleanup} being called even for
 * UMH_WAIT_* wait modes as STATIC_USERMODEHELPER_PATH="" turns all helpers
 * into a successful no-op.
 */
#ifndef CONFIG_RUST_USERMODE_HELPER_STATE
int call_usermodehelper_exec(struct subprocess_info *sub_info, int wait)
{
	unsigned int state = TASK_UNINTERRUPTIBLE;
	DECLARE_COMPLETION_ONSTACK(done);
	int retval = 0;

	if (!sub_info->path) {
		call_usermodehelper_freeinfo(sub_info);
		return -EINVAL;
	}
	helper_lock();
	if (usermodehelper_disabled) {
		retval = -EBUSY;
		goto out;
	}

	/*
	 * If there is no binary for us to call, then just return and get out of
	 * here.  This allows us to set STATIC_USERMODEHELPER_PATH to "" and
	 * disable all call_usermodehelper() calls.
	 */
	if (strlen(sub_info->path) == 0)
		goto out;

	/*
	 * Set the completion pointer only if there is a waiter.
	 * This makes it possible to use umh_complete to free
	 * the data structure in case of UMH_NO_WAIT.
	 */
	sub_info->complete = (wait == UMH_NO_WAIT) ? NULL : &done;
	sub_info->wait = wait;

	queue_work(system_dfl_wq, &sub_info->work);
	if (wait == UMH_NO_WAIT)	/* task has freed sub_info */
		goto unlock;

	if (wait & UMH_FREEZABLE)
		state |= TASK_FREEZABLE;

	if (wait & UMH_KILLABLE) {
		retval = wait_for_completion_state(&done, state | TASK_KILLABLE);
		if (!retval)
			goto wait_done;

		/* umh_complete() will see NULL and free sub_info */
		if (xchg(&sub_info->complete, NULL))
			goto unlock;

		/*
		 * fallthrough; in case of -ERESTARTSYS now do uninterruptible
		 * wait_for_completion_state(). Since umh_complete() shall call
		 * complete() in a moment if xchg() above returned NULL, this
		 * uninterruptible wait_for_completion_state() will not block
		 * SIGKILL'ed processes for long.
		 */
	}
	wait_for_completion_state(&done, state);

wait_done:
	retval = sub_info->retval;
out:
	call_usermodehelper_freeinfo(sub_info);
unlock:
	helper_unlock();
	return retval;
}
#endif
EXPORT_SYMBOL(call_usermodehelper_exec);

/**
 * call_usermodehelper() - prepare and start a usermode application
 * @path: path to usermode executable
 * @argv: arg vector for process
 * @envp: environment for process
 * @wait: wait for the application to finish and return status.
 *        when UMH_NO_WAIT don't wait at all, but you get no useful error back
 *        when the program couldn't be exec'ed. This makes it safe to call
 *        from interrupt context.
 *
 * This function is the equivalent to use call_usermodehelper_setup() and
 * call_usermodehelper_exec().
 */
#ifndef CONFIG_RUST_USERMODE_HELPER_STATE
int call_usermodehelper(const char *path, char **argv, char **envp, int wait)
{
	struct subprocess_info *info;
	gfp_t gfp_mask = (wait == UMH_NO_WAIT) ? GFP_ATOMIC : GFP_KERNEL;

	info = call_usermodehelper_setup(path, argv, envp, gfp_mask,
					 NULL, NULL, NULL);
	if (info == NULL)
		return -ENOMEM;

	return call_usermodehelper_exec(info, wait);
}
#endif
EXPORT_SYMBOL(call_usermodehelper);

#ifdef CONFIG_RUST_USERMODE_HELPER_STATE

void rust_helper_umh_completion_init(struct completion *comp)
{
	init_completion(comp);
}

int rust_helper_umh_completion_wait(struct completion *comp, unsigned int state)
{
	return wait_for_completion_state(comp, state);
}

void rust_helper_umh_completion_complete(struct completion *comp)
{
	complete(comp);
}

struct subprocess_info *rust_helper_umh_alloc_info(gfp_t gfp_mask)
{
	return kzalloc_obj(struct subprocess_info, gfp_mask);
}

void rust_helper_umh_free_info(struct subprocess_info *info)
{
	kfree(info);
}

void rust_helper_umh_init_work(struct subprocess_info *info,
			       void (*fn)(struct work_struct *))
{
	INIT_WORK(&info->work, fn);
}

void rust_helper_umh_set_path(struct subprocess_info *info, const char *path)
{
#ifdef CONFIG_STATIC_USERMODEHELPER
	info->path = CONFIG_STATIC_USERMODEHELPER_PATH;
#else
	info->path = path;
#endif
}

void rust_helper_umh_set_argv(struct subprocess_info *info, char **argv)
{
	info->argv = argv;
}

void rust_helper_umh_set_envp(struct subprocess_info *info, char **envp)
{
	info->envp = envp;
}

void rust_helper_umh_set_init(struct subprocess_info *info,
			      int (*fn)(struct subprocess_info *info,
					struct cred *new))
{
	info->init = fn;
}

void rust_helper_umh_set_cleanup(struct subprocess_info *info,
				 void (*fn)(struct subprocess_info *info))
{
	info->cleanup = fn;
}

void rust_helper_umh_set_data(struct subprocess_info *info, void *data)
{
	info->data = data;
}

int rust_helper_umh_path_state(const struct subprocess_info *info)
{
	if (!info->path)
		return UMH_PATH_NULL;
	if (!info->path[0])
		return UMH_PATH_EMPTY;
	return UMH_PATH_SET;
}

void rust_helper_umh_set_complete(struct subprocess_info *info,
				  struct completion *comp)
{
	info->complete = comp;
}

struct completion *rust_helper_umh_xchg_complete(struct subprocess_info *info,
						 struct completion *comp)
{
	return xchg(&info->complete, comp);
}

int rust_helper_umh_get_wait(const struct subprocess_info *info)
{
	return info->wait;
}

void rust_helper_umh_set_wait(struct subprocess_info *info, int wait)
{
	info->wait = wait;
}

int rust_helper_umh_get_retval(const struct subprocess_info *info)
{
	return info->retval;
}

void rust_helper_umh_set_retval(struct subprocess_info *info, int retval)
{
	info->retval = retval;
}

int rust_helper_umh_invoke_init(struct subprocess_info *info, struct cred *new)
{
	if (!info->init)
		return 0;
	return info->init(info, new);
}

void rust_helper_umh_invoke_cleanup(struct subprocess_info *info)
{
	if (info->cleanup)
		info->cleanup(info);
}

void rust_helper_umh_flush_signals_current(void)
{
	spin_lock_irq(&current->sighand->siglock);
	flush_signal_handlers(current, 1);
	spin_unlock_irq(&current->sighand->siglock);
}

void rust_helper_umh_set_current_umask(unsigned short umask)
{
	current->fs->umask = umask;
}

void rust_helper_umh_set_current_nice(int nice)
{
	set_user_nice(current, nice);
}

struct cred *rust_helper_umh_prepare_kernel_cred(void)
{
	return prepare_kernel_cred(current);
}

void rust_helper_umh_intersect_cred_caps(struct cred *new_cred)
{
	spin_lock(&umh_sysctl_lock);
	new_cred->cap_bset =
		cap_intersect(usermodehelper_bset, new_cred->cap_bset);
	new_cred->cap_inheritable = cap_intersect(usermodehelper_inheritable,
						  new_cred->cap_inheritable);
	spin_unlock(&umh_sysctl_lock);
}

void rust_helper_umh_commit_creds(struct cred *new_cred)
{
	commit_creds(new_cred);
}

void rust_helper_umh_abort_creds(struct cred *new_cred)
{
	abort_creds(new_cred);
}

void rust_helper_umh_wait_for_initramfs(void)
{
	wait_for_initramfs();
}

int rust_helper_umh_kernel_execve(struct subprocess_info *info)
{
	return kernel_execve(info->path, (const char *const *)info->argv,
			     (const char *const *)info->envp);
}

void __noreturn rust_helper_umh_do_exit(void)
{
	do_exit(0);
}

int rust_helper_umh_user_mode_thread(int (*fn)(void *), void *data,
				     unsigned long flags)
{
	return user_mode_thread(fn, data, flags);
}

void rust_helper_umh_kernel_wait(int pid, int *retval)
{
	kernel_wait(pid, retval);
}

void rust_helper_umh_set_sigchld(bool ignore)
{
	if (ignore)
		kernel_sigaction(SIGCHLD, SIG_IGN);
	else
		kernel_sigaction(SIGCHLD, SIG_DFL);
}

void rust_helper_umh_queue_work(struct subprocess_info *info)
{
	queue_work(system_dfl_wq, &info->work);
}

struct subprocess_info *rust_helper_umh_work_to_info(struct work_struct *work)
{
	return container_of(work, struct subprocess_info, work);
}

void rust_helper_umh_down_read_sem(void)
{
	down_read(&umhelper_sem);
}

void rust_helper_umh_up_read_sem(void)
{
	up_read(&umhelper_sem);
}

void rust_helper_umh_down_write_sem(void)
{
	down_write(&umhelper_sem);
}

void rust_helper_umh_up_write_sem(void)
{
	up_write(&umhelper_sem);
}

void rust_helper_umh_wait_init(wait_queue_entry_t *wait)
{
	init_wait_entry(wait, 0);
}

void rust_helper_umh_prepare_wait(wait_queue_entry_t *wait, unsigned int state)
{
	prepare_to_wait(&usermodehelper_disabled_waitq, wait, state);
}

void rust_helper_umh_finish_wait(wait_queue_entry_t *wait)
{
	finish_wait(&usermodehelper_disabled_waitq, wait);
}

void rust_helper_umh_schedule(void)
{
	schedule();
}

void rust_helper_umh_try_to_freeze(void)
{
	try_to_freeze();
}

long rust_helper_umh_schedule_timeout(long timeout)
{
	return schedule_timeout(timeout);
}

unsigned int rust_helper_umh_read_disable_depth(void)
{
	return usermodehelper_disabled;
}

void rust_helper_umh_set_disable_depth(unsigned int depth)
{
	usermodehelper_disabled = depth;
}

void rust_helper_umh_wake_disable_waiters(void)
{
	wake_up(&usermodehelper_disabled_waitq);
}

void rust_helper_umh_running_inc(void)
{
	atomic_inc(&running_helpers);
	smp_mb__after_atomic();
}

bool rust_helper_umh_running_dec_and_test(void)
{
	return atomic_dec_and_test(&running_helpers);
}

void rust_helper_umh_wake_running_waiters(void)
{
	wake_up(&running_helpers_waitq);
}

long rust_helper_umh_wait_running_zero(void)
{
#ifdef CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST
	long timeout = umh_test_running_timeout;
#else
	long timeout = RUNNING_HELPERS_TIMEOUT;
#endif

	return wait_event_timeout(running_helpers_waitq,
				  atomic_read(&running_helpers) == 0, timeout);
}

u64 rust_helper_umh_cap_read(kernel_cap_t *cap)
{
	u64 value;

	spin_lock(&umh_sysctl_lock);
	value = cap->val;
	spin_unlock(&umh_sysctl_lock);
	return value;
}

void rust_helper_umh_cap_intersect(kernel_cap_t *cap, u64 value)
{
	kernel_cap_t new_cap = { .val = value };

	spin_lock(&umh_sysctl_lock);
	*cap = cap_intersect(*cap, new_cap);
	spin_unlock(&umh_sysctl_lock);
}

void *rust_helper_umh_ctl_table_data(const struct ctl_table *table)
{
	return table->data;
}

bool rust_helper_umh_capable_for_caps(void)
{
	return capable(CAP_SETPCAP) && capable(CAP_SYS_MODULE);
}

int rust_helper_umh_proc_doulongvec_data(const struct ctl_table *source,
					 void *data, int write, void *buffer,
					 size_t *lenp, loff_t *ppos)
{
	struct ctl_table copy = *source;

	copy.data = data;
	return proc_doulongvec_minmax(&copy, write, buffer, lenp, ppos);
}

#endif /* CONFIG_RUST_USERMODE_HELPER_STATE */

#if defined(CONFIG_SYSCTL)
#ifndef CONFIG_RUST_USERMODE_HELPER_STATE
static int proc_cap_handler(const struct ctl_table *table, int write,
			 void *buffer, size_t *lenp, loff_t *ppos)
{
	struct ctl_table t;
	unsigned long cap_array[2];
	kernel_cap_t new_cap, *cap;
	int err;

	if (write && (!capable(CAP_SETPCAP) ||
		      !capable(CAP_SYS_MODULE)))
		return -EPERM;

	/*
	 * convert from the global kernel_cap_t to the ulong array to print to
	 * userspace if this is a read.
	 *
	 * Legacy format: capabilities are exposed as two 32-bit values
	 */
	cap = table->data;
	spin_lock(&umh_sysctl_lock);
	cap_array[0] = (u32) cap->val;
	cap_array[1] = cap->val >> 32;
	spin_unlock(&umh_sysctl_lock);

	t = *table;
	t.data = &cap_array;

	/*
	 * actually read or write and array of ulongs from userspace.  Remember
	 * these are least significant 32 bits first
	 */
	err = proc_doulongvec_minmax(&t, write, buffer, lenp, ppos);
	if (err < 0)
		return err;

	new_cap.val = (u32)cap_array[0];
	new_cap.val += (u64)cap_array[1] << 32;

	/*
	 * Drop everything not in the new_cap (but don't add things)
	 */
	if (write) {
		spin_lock(&umh_sysctl_lock);
		*cap = cap_intersect(*cap, new_cap);
		spin_unlock(&umh_sysctl_lock);
	}

	return 0;
}
#endif /* !CONFIG_RUST_USERMODE_HELPER_STATE */

static const struct ctl_table usermodehelper_table[] = {
	{
		.procname	= "bset",
		.data		= &usermodehelper_bset,
		.maxlen		= 2 * sizeof(unsigned long),
		.mode		= 0600,
		.proc_handler	= proc_cap_handler,
	},
	{
		.procname	= "inheritable",
		.data		= &usermodehelper_inheritable,
		.maxlen		= 2 * sizeof(unsigned long),
		.mode		= 0600,
		.proc_handler	= proc_cap_handler,
	},
};

static int __init init_umh_sysctls(void)
{
	register_sysctl_init("kernel/usermodehelper", usermodehelper_table);
	return 0;
}
early_initcall(init_umh_sysctls);
#endif /* CONFIG_SYSCTL */

#ifdef CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST

long usermode_helper_state_test_bridge(int command, unsigned long arg0,
				       unsigned long arg1, unsigned long arg2)
{
#ifdef CONFIG_SYSCTL
	struct umh_proc_call *call;
#endif
	kernel_cap_t *cap;
	unsigned int depth;

	switch (command) {
	case UMH_TEST_BRIDGE_RESET:
		down_write(&umhelper_sem);
		usermodehelper_disabled = UMH_ENABLED;
		up_write(&umhelper_sem);
		atomic_set(&running_helpers, 0);
		spin_lock(&umh_sysctl_lock);
		usermodehelper_bset = CAP_FULL_SET;
		usermodehelper_inheritable = CAP_FULL_SET;
		spin_unlock(&umh_sysctl_lock);
		umh_test_running_timeout = RUNNING_HELPERS_TIMEOUT;
		return 0;
	case UMH_TEST_BRIDGE_ENABLE:
		down_write(&umhelper_sem);
		usermodehelper_disabled = UMH_ENABLED;
		up_write(&umhelper_sem);
		wake_up(&usermodehelper_disabled_waitq);
		return 0;
	case UMH_TEST_BRIDGE_SET_DISABLED:
		depth = arg0;
		down_write(&umhelper_sem);
		usermodehelper_disabled = depth;
		up_write(&umhelper_sem);
		wake_up(&usermodehelper_disabled_waitq);
		return 0;
	case UMH_TEST_BRIDGE_GET_DISABLED:
		down_read(&umhelper_sem);
		depth = usermodehelper_disabled;
		up_read(&umhelper_sem);
		return depth;
	case UMH_TEST_BRIDGE_GET_RUNNING:
		return atomic_read(&running_helpers);
	case UMH_TEST_BRIDGE_SET_RUNNING:
		atomic_set(&running_helpers, arg0);
		return 0;
	case UMH_TEST_BRIDGE_SET_TIMEOUT:
		umh_test_running_timeout = arg0;
		return 0;
	case UMH_TEST_BRIDGE_HELPER_LOCK:
		helper_lock();
		return 0;
	case UMH_TEST_BRIDGE_HELPER_UNLOCK:
		helper_unlock();
		return 0;
	case UMH_TEST_BRIDGE_EXEC_WORK:
		call_usermodehelper_exec_work(
			&((struct subprocess_info *)arg0)->work);
		return 0;
	case UMH_TEST_BRIDGE_FREE_INFO:
		call_usermodehelper_freeinfo((struct subprocess_info *)arg0);
		return 0;
#ifdef CONFIG_SYSCTL
	case UMH_TEST_BRIDGE_CALL_BSET:
	case UMH_TEST_BRIDGE_CALL_INHERITABLE:
		call = (struct umh_proc_call *)arg0;
		cap = command == UMH_TEST_BRIDGE_CALL_BSET ?
			      &usermodehelper_bset :
			      &usermodehelper_inheritable;
		{
			struct ctl_table table = {
				.data = cap,
				.maxlen = 2 * sizeof(unsigned long),
				.mode = 0600,
				.proc_handler = proc_cap_handler,
			};

			return proc_cap_handler(&table, call->write,
						call->buffer, &call->len,
						&call->pos);
		}
	case UMH_TEST_BRIDGE_GET_BSET:
		spin_lock(&umh_sysctl_lock);
		{
			u64 value = usermodehelper_bset.val;

			spin_unlock(&umh_sysctl_lock);
			return value;
		}
	case UMH_TEST_BRIDGE_GET_INHERITABLE:
		spin_lock(&umh_sysctl_lock);
		{
			u64 value = usermodehelper_inheritable.val;

			spin_unlock(&umh_sysctl_lock);
			return value;
		}
	case UMH_TEST_BRIDGE_SET_BSET:
		spin_lock(&umh_sysctl_lock);
		usermodehelper_bset.val = arg0;
		spin_unlock(&umh_sysctl_lock);
		return 0;
	case UMH_TEST_BRIDGE_SET_INHERITABLE:
		spin_lock(&umh_sysctl_lock);
		usermodehelper_inheritable.val = arg0;
		spin_unlock(&umh_sysctl_lock);
		return 0;
	case UMH_TEST_BRIDGE_CAN_WRITE_CAPS:
		return capable(CAP_SETPCAP) && capable(CAP_SYS_MODULE);
#else
	case UMH_TEST_BRIDGE_CALL_BSET:
	case UMH_TEST_BRIDGE_CALL_INHERITABLE:
	case UMH_TEST_BRIDGE_GET_BSET:
	case UMH_TEST_BRIDGE_GET_INHERITABLE:
	case UMH_TEST_BRIDGE_SET_BSET:
	case UMH_TEST_BRIDGE_SET_INHERITABLE:
	case UMH_TEST_BRIDGE_CAN_WRITE_CAPS:
		return -ENOSYS;
#endif
	default:
		return -EINVAL;
	}
}

#endif /* CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST */
