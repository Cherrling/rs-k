// SPDX-License-Identifier: GPL-2.0-only
/*
 *  Copyright (C) 2006 IBM Corporation
 *
 *  Author: Serge Hallyn <serue@us.ibm.com>
 *
 *  Jun 2006 - namespaces support
 *             OpenVZ, SWsoft Inc.
 *             Pavel Emelianov <xemul@openvz.org>
 */

#include <linux/slab.h>
#include <linux/export.h>
#include <linux/nsproxy.h>
#include <linux/ns/ns_common_types.h>
#include <linux/init_task.h>
#include <linux/mnt_namespace.h>
#include <linux/utsname.h>
#include <linux/pid_namespace.h>
#include <net/net_namespace.h>
#include <linux/ipc_namespace.h>
#include <linux/time_namespace.h>
#include <linux/fs_struct.h>
#include <linux/proc_fs.h>
#include <linux/proc_ns.h>
#include <linux/file.h>
#include <linux/syscalls.h>
#include <linux/cgroup.h>
#include <linux/perf_event.h>
#include <linux/nstree.h>
#include <linux/capability.h>
#include <linux/cred.h>
#include <linux/nsproxy-rust.h>
#include <linux/unshare-setns-state-rust.h>

static struct kmem_cache *nsproxy_cachep;

struct nsproxy init_nsproxy = {
	.count			= REFCOUNT_INIT(1),
	.uts_ns			= &init_uts_ns,
#if defined(CONFIG_POSIX_MQUEUE) || defined(CONFIG_SYSVIPC)
	.ipc_ns			= &init_ipc_ns,
#endif
	.mnt_ns			= NULL,
	.pid_ns_for_children	= &init_pid_ns,
#ifdef CONFIG_NET
	.net_ns			= &init_net,
#endif
#ifdef CONFIG_CGROUPS
	.cgroup_ns		= &init_cgroup_ns,
#endif
#ifdef CONFIG_TIME_NS
	.time_ns		= &init_time_ns,
	.time_ns_for_children	= &init_time_ns,
#endif
};

#ifdef CONFIG_RUST_NSPROXY_LIFECYCLE

struct nsproxy *rust_helper_nsproxy_alloc(void)
{
	struct nsproxy *ns;

	ns = kmem_cache_alloc(nsproxy_cachep, GFP_KERNEL);
	if (ns)
		refcount_set(&ns->count, 1);
	return ns;
}

void rust_helper_nsproxy_free_object(struct nsproxy *ns)
{
	kmem_cache_free(nsproxy_cachep, ns);
}

void rust_helper_nsproxy_get(struct nsproxy *ns)
{
	get_nsproxy(ns);
}

void rust_helper_nsproxy_put(struct nsproxy *ns)
{
	put_nsproxy(ns);
}

void rust_helper_nsproxy_active_get(struct nsproxy *ns)
{
	nsproxy_ns_active_get(ns);
}

void rust_helper_nsproxy_active_put(struct nsproxy *ns)
{
	nsproxy_ns_active_put(ns);
}

u64 rust_helper_nsproxy_nonuser_flags(void)
{
	return CLONE_NS_ALL & ~CLONE_NEWUSER;
}

u64 rust_helper_nsproxy_empty_mntns_flag(void)
{
	return UNSHARE_EMPTY_MNTNS;
}

u64 rust_helper_nsproxy_clone_empty_mntns_flag(void)
{
	return CLONE_EMPTY_MNTNS;
}

struct task_struct *rust_helper_nsproxy_current(void)
{
	return current;
}

struct nsproxy *rust_helper_nsproxy_task(const struct task_struct *task)
{
	return task->nsproxy;
}

void rust_helper_nsproxy_set_task(struct task_struct *task, struct nsproxy *ns)
{
	task->nsproxy = ns;
}

struct nsproxy *rust_helper_nsproxy_swap_task(struct task_struct *task,
					      struct nsproxy *new)
{
	struct nsproxy *old;

	task_lock(task);
	old = task->nsproxy;
	task->nsproxy = new;
	task_unlock(task);
	return old;
}

struct user_namespace *
rust_helper_nsproxy_task_user_ns(struct task_struct *task)
{
	return task_cred_xxx(task, user_ns);
}

struct user_namespace *
rust_helper_nsproxy_cred_user_ns(const struct cred *cred)
{
	return cred->user_ns;
}

struct user_namespace *rust_helper_nsproxy_current_user_ns(void)
{
	return current_user_ns();
}

struct fs_struct *rust_helper_nsproxy_task_fs(struct task_struct *task)
{
	return task->fs;
}

struct fs_struct *rust_helper_nsproxy_current_fs(void)
{
	return current->fs;
}

bool rust_helper_nsproxy_capable(struct user_namespace *user_ns)
{
	return ns_capable(user_ns, CAP_SYS_ADMIN);
}

void rust_helper_nsproxy_might_sleep(void)
{
	might_sleep();
}

struct mnt_namespace *
rust_helper_nsproxy_copy_mnt(u64 flags, struct mnt_namespace *old,
			     struct user_namespace *user_ns,
			     struct fs_struct *new_fs)
{
	return copy_mnt_ns(flags, old, user_ns, new_fs);
}

struct uts_namespace *
rust_helper_nsproxy_copy_uts(u64 flags, struct uts_namespace *old,
			     struct user_namespace *user_ns)
{
	return copy_utsname(flags, user_ns, old);
}

struct ipc_namespace *
rust_helper_nsproxy_copy_ipc(u64 flags, struct ipc_namespace *old,
			     struct user_namespace *user_ns)
{
	return copy_ipcs(flags, user_ns, old);
}

struct pid_namespace *
rust_helper_nsproxy_copy_pid(u64 flags, struct pid_namespace *old,
			     struct user_namespace *user_ns)
{
	return copy_pid_ns(flags, user_ns, old);
}

struct cgroup_namespace *
rust_helper_nsproxy_copy_cgroup(u64 flags, struct cgroup_namespace *old,
				struct user_namespace *user_ns)
{
	return copy_cgroup_ns(flags, user_ns, old);
}

struct net *
rust_helper_nsproxy_copy_net(u64 flags, struct net *old,
			     struct user_namespace *user_ns)
{
	return copy_net_ns(flags, user_ns, old);
}

struct time_namespace *
rust_helper_nsproxy_copy_time(u64 flags, struct time_namespace *old,
			      struct user_namespace *user_ns)
{
	return copy_time_ns(flags, user_ns, old);
}

struct time_namespace *
rust_helper_nsproxy_get_time(struct time_namespace *ns)
{
	return get_time_ns(ns);
}

struct mnt_namespace *rust_helper_nsproxy_mnt(const struct nsproxy *ns)
{
	return ns->mnt_ns;
}

struct uts_namespace *rust_helper_nsproxy_uts(const struct nsproxy *ns)
{
	return ns->uts_ns;
}

struct ipc_namespace *rust_helper_nsproxy_ipc(const struct nsproxy *ns)
{
	return ns->ipc_ns;
}

struct pid_namespace *rust_helper_nsproxy_pid(const struct nsproxy *ns)
{
	return ns->pid_ns_for_children;
}

struct cgroup_namespace *
rust_helper_nsproxy_cgroup(const struct nsproxy *ns)
{
	return ns->cgroup_ns;
}

struct net *rust_helper_nsproxy_net(const struct nsproxy *ns)
{
	return ns->net_ns;
}

struct time_namespace *
rust_helper_nsproxy_time(const struct nsproxy *ns)
{
	return ns->time_ns;
}

struct time_namespace *
rust_helper_nsproxy_time_for_children(const struct nsproxy *ns)
{
	return ns->time_ns_for_children;
}

void rust_helper_nsproxy_set_mnt(struct nsproxy *ns,
				 struct mnt_namespace *mnt)
{
	ns->mnt_ns = mnt;
}

void rust_helper_nsproxy_set_uts(struct nsproxy *ns,
				 struct uts_namespace *uts)
{
	ns->uts_ns = uts;
}

void rust_helper_nsproxy_set_ipc(struct nsproxy *ns,
				 struct ipc_namespace *ipc)
{
	ns->ipc_ns = ipc;
}

void rust_helper_nsproxy_set_pid(struct nsproxy *ns,
				 struct pid_namespace *pid)
{
	ns->pid_ns_for_children = pid;
}

void rust_helper_nsproxy_set_cgroup(struct nsproxy *ns,
				    struct cgroup_namespace *cgroup)
{
	ns->cgroup_ns = cgroup;
}

void rust_helper_nsproxy_set_net(struct nsproxy *ns, struct net *net)
{
	ns->net_ns = net;
}

void rust_helper_nsproxy_set_time(struct nsproxy *ns,
				  struct time_namespace *time)
{
	ns->time_ns = time;
}

void rust_helper_nsproxy_set_time_for_children(struct nsproxy *ns,
					       struct time_namespace *time)
{
	ns->time_ns_for_children = time;
}

void rust_helper_nsproxy_put_mnt(struct mnt_namespace *ns)
{
	put_mnt_ns(ns);
}

void rust_helper_nsproxy_put_uts(struct uts_namespace *ns)
{
	put_uts_ns(ns);
}

void rust_helper_nsproxy_put_ipc(struct ipc_namespace *ns)
{
	put_ipc_ns(ns);
}

void rust_helper_nsproxy_put_pid(struct pid_namespace *ns)
{
	put_pid_ns(ns);
}

void rust_helper_nsproxy_put_cgroup(struct cgroup_namespace *ns)
{
	put_cgroup_ns(ns);
}

void rust_helper_nsproxy_put_net(struct net *ns)
{
	put_net(ns);
}

void rust_helper_nsproxy_put_time(struct time_namespace *ns)
{
	put_time_ns(ns);
}

void rust_helper_nsproxy_user_ns_active_get(struct user_namespace *ns)
{
	ns_ref_active_get(ns);
}

void rust_helper_nsproxy_user_ns_active_put(struct user_namespace *ns)
{
	ns_ref_active_put(ns);
}

bool rust_helper_nsproxy_time_equal(const struct nsproxy *ns)
{
	return ns->time_ns_for_children == ns->time_ns;
}

void rust_helper_nsproxy_timens_on_fork(struct nsproxy *ns,
					struct task_struct *task)
{
	timens_on_fork(ns, task);
}

bool rust_helper_nsproxy_is_err(const void *ptr)
{
	return IS_ERR(ptr);
}

long rust_helper_nsproxy_ptr_err(const void *ptr)
{
	return PTR_ERR(ptr);
}

void *rust_helper_nsproxy_err_ptr(long error)
{
	return ERR_PTR(error);
}

#endif /* CONFIG_RUST_NSPROXY_LIFECYCLE */

#ifndef CONFIG_RUST_NSPROXY_LIFECYCLE

static inline struct nsproxy *create_nsproxy(void)
{
	struct nsproxy *nsproxy;

	nsproxy = kmem_cache_alloc(nsproxy_cachep, GFP_KERNEL);
	if (nsproxy)
		refcount_set(&nsproxy->count, 1);
	return nsproxy;
}

void nsproxy_free(struct nsproxy *ns)
{
	put_mnt_ns(ns->mnt_ns);
	put_uts_ns(ns->uts_ns);
	put_ipc_ns(ns->ipc_ns);
	put_pid_ns(ns->pid_ns_for_children);
	put_time_ns(ns->time_ns);
	put_time_ns(ns->time_ns_for_children);
	put_cgroup_ns(ns->cgroup_ns);
	put_net(ns->net_ns);
	kmem_cache_free(nsproxy_cachep, ns);
}

void deactivate_nsproxy(struct nsproxy *ns)
{
	nsproxy_ns_active_put(ns);
	nsproxy_free(ns);
}

/*
 * Create new nsproxy and all of its the associated namespaces.
 * Return the newly created nsproxy.  Do not attach this to the task,
 * leave it to the caller to do proper locking and attach it to task.
 */
static struct nsproxy *create_new_namespaces(u64 flags,
	struct task_struct *tsk, struct user_namespace *user_ns,
	struct fs_struct *new_fs)
{
	struct nsproxy *new_nsp;
	int err;

	new_nsp = create_nsproxy();
	if (!new_nsp)
		return ERR_PTR(-ENOMEM);

	new_nsp->mnt_ns = copy_mnt_ns(flags, tsk->nsproxy->mnt_ns,
				      user_ns, new_fs);
	if (IS_ERR(new_nsp->mnt_ns)) {
		err = PTR_ERR(new_nsp->mnt_ns);
		goto out_ns;
	}

	new_nsp->uts_ns = copy_utsname(flags, user_ns, tsk->nsproxy->uts_ns);
	if (IS_ERR(new_nsp->uts_ns)) {
		err = PTR_ERR(new_nsp->uts_ns);
		goto out_uts;
	}

	new_nsp->ipc_ns = copy_ipcs(flags, user_ns, tsk->nsproxy->ipc_ns);
	if (IS_ERR(new_nsp->ipc_ns)) {
		err = PTR_ERR(new_nsp->ipc_ns);
		goto out_ipc;
	}

	new_nsp->pid_ns_for_children =
		copy_pid_ns(flags, user_ns, tsk->nsproxy->pid_ns_for_children);
	if (IS_ERR(new_nsp->pid_ns_for_children)) {
		err = PTR_ERR(new_nsp->pid_ns_for_children);
		goto out_pid;
	}

	new_nsp->cgroup_ns = copy_cgroup_ns(flags, user_ns,
					    tsk->nsproxy->cgroup_ns);
	if (IS_ERR(new_nsp->cgroup_ns)) {
		err = PTR_ERR(new_nsp->cgroup_ns);
		goto out_cgroup;
	}

	new_nsp->net_ns = copy_net_ns(flags, user_ns, tsk->nsproxy->net_ns);
	if (IS_ERR(new_nsp->net_ns)) {
		err = PTR_ERR(new_nsp->net_ns);
		goto out_net;
	}

	new_nsp->time_ns_for_children = copy_time_ns(flags, user_ns,
					tsk->nsproxy->time_ns_for_children);
	if (IS_ERR(new_nsp->time_ns_for_children)) {
		err = PTR_ERR(new_nsp->time_ns_for_children);
		goto out_time;
	}
	new_nsp->time_ns = get_time_ns(tsk->nsproxy->time_ns);

	return new_nsp;

out_time:
	put_net(new_nsp->net_ns);
out_net:
	put_cgroup_ns(new_nsp->cgroup_ns);
out_cgroup:
	put_pid_ns(new_nsp->pid_ns_for_children);
out_pid:
	put_ipc_ns(new_nsp->ipc_ns);
out_ipc:
	put_uts_ns(new_nsp->uts_ns);
out_uts:
	put_mnt_ns(new_nsp->mnt_ns);
out_ns:
	kmem_cache_free(nsproxy_cachep, new_nsp);
	return ERR_PTR(err);
}

/*
 * called from clone.  This now handles copy for nsproxy and all
 * namespaces therein.
 */
int copy_namespaces(u64 flags, struct task_struct *tsk)
{
	struct nsproxy *old_ns = tsk->nsproxy;
	struct user_namespace *user_ns = task_cred_xxx(tsk, user_ns);
	struct nsproxy *new_ns;

	if (likely(!(flags & (CLONE_NS_ALL & ~CLONE_NEWUSER)))) {
		if ((flags & CLONE_VM) ||
		    likely(old_ns->time_ns_for_children == old_ns->time_ns)) {
			get_nsproxy(old_ns);
			return 0;
		}
	} else if (!ns_capable(user_ns, CAP_SYS_ADMIN))
		return -EPERM;

	/*
	 * CLONE_NEWIPC must detach from the undolist: after switching
	 * to a new ipc namespace, the semaphore arrays from the old
	 * namespace are unreachable.  In clone parlance, CLONE_SYSVSEM
	 * means share undolist with parent, so we must forbid using
	 * it along with CLONE_NEWIPC.
	 */
	if ((flags & (CLONE_NEWIPC | CLONE_SYSVSEM)) ==
		(CLONE_NEWIPC | CLONE_SYSVSEM))
		return -EINVAL;

	new_ns = create_new_namespaces(flags, tsk, user_ns, tsk->fs);
	if (IS_ERR(new_ns))
		return  PTR_ERR(new_ns);

	if ((flags & CLONE_VM) == 0)
		timens_on_fork(new_ns, tsk);

	nsproxy_ns_active_get(new_ns);
	tsk->nsproxy = new_ns;
	return 0;
}

/*
 * Called from unshare. Unshare all the namespaces part of nsproxy.
 * On success, returns the new nsproxy.
 */
int unshare_nsproxy_namespaces(unsigned long unshare_flags,
	struct nsproxy **new_nsp, struct cred *new_cred, struct fs_struct *new_fs)
{
	struct user_namespace *user_ns;
	u64 flags = unshare_flags;
	int err = 0;

	if (!(flags & (CLONE_NS_ALL & ~CLONE_NEWUSER)))
		return 0;

	user_ns = new_cred ? new_cred->user_ns : current_user_ns();
	if (!ns_capable(user_ns, CAP_SYS_ADMIN))
		return -EPERM;

	/*
	 * Convert the 32-bit UNSHARE_EMPTY_MNTNS (which aliases
	 * CLONE_PARENT_SETTID) to the unique 64-bit CLONE_EMPTY_MNTNS.
	 */
	if (flags & UNSHARE_EMPTY_MNTNS) {
		flags &= ~(u64)UNSHARE_EMPTY_MNTNS;
		flags |= CLONE_EMPTY_MNTNS;
	}

	*new_nsp = create_new_namespaces(flags, current, user_ns,
					 new_fs ? new_fs : current->fs);
	if (IS_ERR(*new_nsp)) {
		err = PTR_ERR(*new_nsp);
		goto out;
	}

out:
	return err;
}

void switch_task_namespaces(struct task_struct *p, struct nsproxy *new)
{
	struct nsproxy *ns;

	might_sleep();

	if (new)
		nsproxy_ns_active_get(new);

	task_lock(p);
	ns = p->nsproxy;
	p->nsproxy = new;
	task_unlock(p);

	if (ns)
		put_nsproxy(ns);
}

void exit_nsproxy_namespaces(struct task_struct *p)
{
	switch_task_namespaces(p, NULL);
}

void switch_cred_namespaces(const struct cred *old, const struct cred *new)
{
	ns_ref_active_get(new->user_ns);
	ns_ref_active_put(old->user_ns);
}

void get_cred_namespaces(struct task_struct *tsk)
{
	ns_ref_active_get(tsk->real_cred->user_ns);
}

void exit_cred_namespaces(struct task_struct *tsk)
{
	ns_ref_active_put(tsk->real_cred->user_ns);
}

int exec_task_namespaces(void)
{
	struct task_struct *tsk = current;
	struct nsproxy *new;

	if (tsk->nsproxy->time_ns_for_children == tsk->nsproxy->time_ns)
		return 0;

	new = create_new_namespaces(0, tsk, current_user_ns(), tsk->fs);
	if (IS_ERR(new))
		return PTR_ERR(new);

	timens_on_fork(new, tsk);
	switch_task_namespaces(tsk, new);
	return 0;
}

#endif /* !CONFIG_RUST_NSPROXY_LIFECYCLE */

#ifdef CONFIG_NSPROXY_LIFECYCLE_KUNIT_TEST
struct nsproxy *nsproxy_test_create(void)
{
	return create_new_namespaces(0, current, current_user_ns(), current->fs);
}
#endif

#ifdef CONFIG_RUST_UNSHARE_SETNS_STATE

unsigned long rust_helper_setns_supported_flags(void)
{
	unsigned long flags = CLONE_NEWNS;

#ifdef CONFIG_USER_NS
	flags |= CLONE_NEWUSER;
#endif
#ifdef CONFIG_PID_NS
	flags |= CLONE_NEWPID;
#endif
#ifdef CONFIG_UTS_NS
	flags |= CLONE_NEWUTS;
#endif
#ifdef CONFIG_IPC_NS
	flags |= CLONE_NEWIPC;
#endif
#ifdef CONFIG_CGROUPS
	flags |= CLONE_NEWCGROUP;
#endif
#ifdef CONFIG_NET_NS
	flags |= CLONE_NEWNET;
#endif
#ifdef CONFIG_TIME_NS
	flags |= CLONE_NEWTIME;
#endif

	return flags;
}

unsigned long rust_helper_setns_all_flags(void)
{
	return CLONE_NS_ALL;
}

int rust_helper_setns_file_kind(struct file *file, struct ns_common **ns,
				struct pid **pid)
{
	if (proc_ns_file(file)) {
		*ns = get_proc_ns(file_inode(file));
		return RUST_SETNS_FILE_PROC_NS;
	}

	*pid = pidfd_pid(file);
	if (!IS_ERR(*pid))
		return RUST_SETNS_FILE_PIDFD;

	*pid = NULL;
	return RUST_SETNS_FILE_INVALID;
}

unsigned int rust_helper_setns_ns_type(const struct ns_common *ns)
{
	return ns->ns_type;
}

void rust_helper_setns_init_nsset(struct nsset *nsset)
{
	*nsset = (struct nsset){};
}

void rust_helper_setns_set_flags(struct nsset *nsset, unsigned int flags)
{
	nsset->flags = flags;
}

unsigned int rust_helper_setns_flags(const struct nsset *nsset)
{
	return nsset->flags;
}

void rust_helper_setns_set_proxy(struct nsset *nsset, struct nsproxy *proxy)
{
	nsset->nsproxy = proxy;
}

struct nsproxy *rust_helper_setns_proxy(const struct nsset *nsset)
{
	return nsset->nsproxy;
}

void rust_helper_setns_set_cred(struct nsset *nsset, const struct cred *cred)
{
	nsset->cred = cred;
}

struct cred *rust_helper_setns_cred(struct nsset *nsset)
{
	return nsset_cred(nsset);
}

void rust_helper_setns_set_fs(struct nsset *nsset, struct fs_struct *fs)
{
	nsset->fs = fs;
}

struct fs_struct *rust_helper_setns_fs(const struct nsset *nsset)
{
	return nsset->fs;
}

struct cred *rust_helper_setns_prepare_creds(void)
{
	return prepare_creds();
}

struct cred *rust_helper_setns_current_cred(void)
{
	return (struct cred *)current_cred();
}

void rust_helper_setns_put_cred(const struct cred *cred)
{
	put_cred(cred);
}

struct fs_struct *rust_helper_setns_current_fs(void)
{
	return current->fs;
}

struct fs_struct *rust_helper_setns_copy_fs(struct fs_struct *fs)
{
	return copy_fs_struct(fs);
}

void rust_helper_setns_free_fs(struct fs_struct *fs)
{
	free_fs_struct(fs);
}

struct task_struct *rust_helper_setns_current(void)
{
	return current;
}

int rust_helper_setns_install(struct nsset *nsset, struct ns_common *ns)
{
	return ns->ops->install(nsset, ns);
}

void rust_helper_setns_rcu_read_lock(void)
{
	rcu_read_lock();
}

void rust_helper_setns_rcu_read_unlock(void)
{
	rcu_read_unlock();
}

struct task_struct *rust_helper_setns_pid_task(struct pid *pid)
{
	return pid_task(pid, PIDTYPE_PID);
}

bool rust_helper_setns_ptrace_may_access(struct task_struct *task)
{
	return ptrace_may_access(task, PTRACE_MODE_READ_REALCREDS);
}

struct nsproxy *rust_helper_setns_get_target_proxy(struct task_struct *task)
{
	struct nsproxy *nsproxy;

	task_lock(task);
	nsproxy = task->nsproxy;
	if (nsproxy)
		get_nsproxy(nsproxy);
	task_unlock(task);
	return nsproxy;
}

struct pid_namespace *
rust_helper_setns_get_target_pid_ns(struct task_struct *task)
{
#ifdef CONFIG_PID_NS
	struct pid_namespace *ns = task_active_pid_ns(task);

	if (ns)
		get_pid_ns(ns);
	return ns;
#else
	(void)task;
	return NULL;
#endif
}

struct user_namespace *
rust_helper_setns_get_target_user_ns(struct task_struct *task)
{
	return get_user_ns(__task_cred(task)->user_ns);
}

void rust_helper_setns_put_pid_ns(struct pid_namespace *ns)
{
#ifdef CONFIG_PID_NS
	put_pid_ns(ns);
#else
	(void)ns;
#endif
}

void rust_helper_setns_put_user_ns(struct user_namespace *ns)
{
	put_user_ns(ns);
}

struct ns_common *rust_helper_setns_mnt_common(struct mnt_namespace *ns)
{
	return from_mnt_ns(ns);
}

struct ns_common *rust_helper_setns_user_common(struct user_namespace *ns)
{
	return to_ns_common(ns);
}

struct ns_common *rust_helper_setns_uts_common(struct uts_namespace *ns)
{
	return to_ns_common(ns);
}

struct ns_common *rust_helper_setns_ipc_common(struct ipc_namespace *ns)
{
	return to_ns_common(ns);
}

struct ns_common *rust_helper_setns_pid_common(struct pid_namespace *ns)
{
	return to_ns_common(ns);
}

struct ns_common *rust_helper_setns_cgroup_common(struct cgroup_namespace *ns)
{
	return to_ns_common(ns);
}

struct ns_common *rust_helper_setns_net_common(struct net *ns)
{
	return to_ns_common(ns);
}

struct ns_common *rust_helper_setns_time_common(struct time_namespace *ns)
{
	return to_ns_common(ns);
}

void rust_helper_setns_commit_creds(struct cred *cred)
{
	commit_creds(cred);
}

void rust_helper_setns_set_fs_root(struct fs_struct *fs,
				   const struct fs_struct *new_fs)
{
	set_fs_root(fs, &new_fs->root);
}

void rust_helper_setns_set_fs_pwd(struct fs_struct *fs,
				  const struct fs_struct *new_fs)
{
	set_fs_pwd(fs, &new_fs->pwd);
}

void rust_helper_setns_exit_sem(struct task_struct *task)
{
#ifdef CONFIG_IPC_NS
	exit_sem(task);
#else
	(void)task;
#endif
}

void rust_helper_setns_timens_commit(struct task_struct *task,
				     struct time_namespace *ns)
{
	timens_commit(task, ns);
}

void rust_helper_setns_perf_event_namespaces(struct task_struct *task)
{
	perf_event_namespaces(task);
}

#endif /* CONFIG_RUST_UNSHARE_SETNS_STATE */

#ifndef CONFIG_RUST_UNSHARE_SETNS_STATE

int check_setns_flags(unsigned long flags)
{
	if (!flags || (flags & ~CLONE_NS_ALL))
		return -EINVAL;

#ifndef CONFIG_USER_NS
	if (flags & CLONE_NEWUSER)
		return -EINVAL;
#endif
#ifndef CONFIG_PID_NS
	if (flags & CLONE_NEWPID)
		return -EINVAL;
#endif
#ifndef CONFIG_UTS_NS
	if (flags & CLONE_NEWUTS)
		return -EINVAL;
#endif
#ifndef CONFIG_IPC_NS
	if (flags & CLONE_NEWIPC)
		return -EINVAL;
#endif
#ifndef CONFIG_CGROUPS
	if (flags & CLONE_NEWCGROUP)
		return -EINVAL;
#endif
#ifndef CONFIG_NET_NS
	if (flags & CLONE_NEWNET)
		return -EINVAL;
#endif
#ifndef CONFIG_TIME_NS
	if (flags & CLONE_NEWTIME)
		return -EINVAL;
#endif

	return 0;
}

static void put_nsset(struct nsset *nsset)
{
	unsigned flags = nsset->flags;

	if (flags & CLONE_NEWUSER)
		put_cred(nsset_cred(nsset));
	/*
	 * We only created a temporary copy if we attached to more than just
	 * the mount namespace.
	 */
	if (nsset->fs && (flags & CLONE_NEWNS) && (flags & ~CLONE_NEWNS))
		free_fs_struct(nsset->fs);
	if (nsset->nsproxy)
		nsproxy_free(nsset->nsproxy);
}

static int prepare_nsset(unsigned flags, struct nsset *nsset)
{
	struct task_struct *me = current;

	nsset->nsproxy = create_new_namespaces(0, me, current_user_ns(), me->fs);
	if (IS_ERR(nsset->nsproxy))
		return PTR_ERR(nsset->nsproxy);

	if (flags & CLONE_NEWUSER)
		nsset->cred = prepare_creds();
	else
		nsset->cred = current_cred();
	if (!nsset->cred)
		goto out;

	/* Only create a temporary copy of fs_struct if we really need to. */
	if (flags == CLONE_NEWNS) {
		nsset->fs = me->fs;
	} else if (flags & CLONE_NEWNS) {
		nsset->fs = copy_fs_struct(me->fs);
		if (!nsset->fs)
			goto out;
	}

	nsset->flags = flags;
	return 0;

out:
	put_nsset(nsset);
	return -ENOMEM;
}

static inline int validate_ns(struct nsset *nsset, struct ns_common *ns)
{
	return ns->ops->install(nsset, ns);
}

/*
 * This is the inverse operation to unshare().
 * Ordering is equivalent to the standard ordering used everywhere else
 * during unshare and process creation. The switch to the new set of
 * namespaces occurs at the point of no return after installation of
 * all requested namespaces was successful in commit_nsset().
 */
static int validate_nsset(struct nsset *nsset, struct pid *pid)
{
	int ret = 0;
	unsigned flags = nsset->flags;
	struct user_namespace *user_ns = NULL;
	struct pid_namespace *pid_ns = NULL;
	struct nsproxy *nsp;
	struct task_struct *tsk;

	/* Take a "snapshot" of the target task's namespaces. */
	rcu_read_lock();
	tsk = pid_task(pid, PIDTYPE_PID);
	if (!tsk) {
		rcu_read_unlock();
		return -ESRCH;
	}

	if (!ptrace_may_access(tsk, PTRACE_MODE_READ_REALCREDS)) {
		rcu_read_unlock();
		return -EPERM;
	}

	task_lock(tsk);
	nsp = tsk->nsproxy;
	if (nsp)
		get_nsproxy(nsp);
	task_unlock(tsk);
	if (!nsp) {
		rcu_read_unlock();
		return -ESRCH;
	}

#ifdef CONFIG_PID_NS
	if (flags & CLONE_NEWPID) {
		pid_ns = task_active_pid_ns(tsk);
		if (unlikely(!pid_ns)) {
			rcu_read_unlock();
			ret = -ESRCH;
			goto out;
		}
		get_pid_ns(pid_ns);
	}
#endif

#ifdef CONFIG_USER_NS
	if (flags & CLONE_NEWUSER)
		user_ns = get_user_ns(__task_cred(tsk)->user_ns);
#endif
	rcu_read_unlock();

	/*
	 * Install requested namespaces. The caller will have
	 * verified earlier that the requested namespaces are
	 * supported on this kernel. We don't report errors here
	 * if a namespace is requested that isn't supported.
	 */
#ifdef CONFIG_USER_NS
	if (flags & CLONE_NEWUSER) {
		ret = validate_ns(nsset, &user_ns->ns);
		if (ret)
			goto out;
	}
#endif

	if (flags & CLONE_NEWNS) {
		ret = validate_ns(nsset, from_mnt_ns(nsp->mnt_ns));
		if (ret)
			goto out;
	}

#ifdef CONFIG_UTS_NS
	if (flags & CLONE_NEWUTS) {
		ret = validate_ns(nsset, &nsp->uts_ns->ns);
		if (ret)
			goto out;
	}
#endif

#ifdef CONFIG_IPC_NS
	if (flags & CLONE_NEWIPC) {
		ret = validate_ns(nsset, &nsp->ipc_ns->ns);
		if (ret)
			goto out;
	}
#endif

#ifdef CONFIG_PID_NS
	if (flags & CLONE_NEWPID) {
		ret = validate_ns(nsset, &pid_ns->ns);
		if (ret)
			goto out;
	}
#endif

#ifdef CONFIG_CGROUPS
	if (flags & CLONE_NEWCGROUP) {
		ret = validate_ns(nsset, &nsp->cgroup_ns->ns);
		if (ret)
			goto out;
	}
#endif

#ifdef CONFIG_NET_NS
	if (flags & CLONE_NEWNET) {
		ret = validate_ns(nsset, &nsp->net_ns->ns);
		if (ret)
			goto out;
	}
#endif

#ifdef CONFIG_TIME_NS
	if (flags & CLONE_NEWTIME) {
		ret = validate_ns(nsset, &nsp->time_ns->ns);
		if (ret)
			goto out;
	}
#endif

out:
	if (pid_ns)
		put_pid_ns(pid_ns);
	if (nsp)
		put_nsproxy(nsp);
	put_user_ns(user_ns);

	return ret;
}

/*
 * This is the point of no return. There are just a few namespaces
 * that do some actual work here and it's sufficiently minimal that
 * a separate ns_common operation seems unnecessary for now.
 * Unshare is doing the same thing. If we'll end up needing to do
 * more in a given namespace or a helper here is ultimately not
 * exported anymore a simple commit handler for each namespace
 * should be added to ns_common.
 */
static void commit_nsset(struct nsset *nsset)
{
	unsigned flags = nsset->flags;
	struct task_struct *me = current;

#ifdef CONFIG_USER_NS
	if (flags & CLONE_NEWUSER) {
		/* transfer ownership */
		commit_creds(nsset_cred(nsset));
		nsset->cred = NULL;
	}
#endif

	/* We only need to commit if we have used a temporary fs_struct. */
	if ((flags & CLONE_NEWNS) && (flags & ~CLONE_NEWNS)) {
		set_fs_root(me->fs, &nsset->fs->root);
		set_fs_pwd(me->fs, &nsset->fs->pwd);
	}

#ifdef CONFIG_IPC_NS
	if (flags & CLONE_NEWIPC)
		exit_sem(me);
#endif

#ifdef CONFIG_TIME_NS
	if (flags & CLONE_NEWTIME)
		timens_commit(me, nsset->nsproxy->time_ns);
#endif

	/* transfer ownership */
	switch_task_namespaces(me, nsset->nsproxy);
	nsset->nsproxy = NULL;
}

int ksys_setns(struct file *file, int flags)
{
	struct ns_common *ns = NULL;
	struct nsset nsset = {};
	int err = 0;

	if (proc_ns_file(file)) {
		ns = get_proc_ns(file_inode(file));
		if (flags && (ns->ns_type != flags))
			err = -EINVAL;
		flags = ns->ns_type;
	} else if (!IS_ERR(pidfd_pid(file))) {
		err = check_setns_flags(flags);
	} else {
		err = -EINVAL;
	}
	if (err)
		goto out;

	err = prepare_nsset(flags, &nsset);
	if (err)
		goto out;

	if (proc_ns_file(file))
		err = validate_ns(&nsset, ns);
	else
		err = validate_nsset(&nsset, pidfd_pid(file));
	if (!err) {
		commit_nsset(&nsset);
		perf_event_namespaces(current);
	}
	put_nsset(&nsset);
out:
	return err;
}

#endif /* !CONFIG_RUST_UNSHARE_SETNS_STATE */

SYSCALL_DEFINE2(setns, int, fd, int, flags)
{
	CLASS(fd, f)(fd);

	if (fd_empty(f))
		return -EBADF;

	return ksys_setns(fd_file(f), flags);
}

int __init nsproxy_cache_init(void)
{
	nsproxy_cachep = KMEM_CACHE(nsproxy, SLAB_PANIC|SLAB_ACCOUNT);
	return 0;
}
